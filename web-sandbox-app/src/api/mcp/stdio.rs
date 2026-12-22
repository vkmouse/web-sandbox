//! stdio MCP server：一行一則 JSON-RPC（stdin 進、stdout 出）。
//!
//! * **stdout 只寫協定訊息**，log 一律走 stderr。
//! * 每個 request 各開一個執行緒處理，回應統一交給單一 writer，避免兩則回應的字交錯。
//! * stdin 關閉（client 結束）時 `serve` 返回，由呼叫端讓程式結束。
//! * 工具呼叫透過 `dispatch` 交給主執行緒；這裡只負責協定，不碰 WebView。
//!
//! Windows 的 GUI subsystem 執行檔由 client 啟動時 stdio 是否正常（V1）尚未驗證；
//! 若有問題，只需要換掉這個檔案裡「讀 stdin、寫 stdout」的部分。
use super::{tools, McpCall, ToolOutcome};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const ERR_PARSE: i64 = -32700;
const ERR_INVALID_REQUEST: i64 = -32600;
const ERR_METHOD_NOT_FOUND: i64 = -32601;
const ERR_INVALID_PARAMS: i64 = -32602;

/// client 沒帶 protocolVersion 時回的版本。
const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

/// 單次工具呼叫等待結果的上限。各工具自己的逾時（例如 wait_for 最多 60 秒）要比這個短，
/// 之後的任務會依工具調整。
pub const CALL_TIMEOUT: Duration = Duration::from_secs(90);

/// 把工具呼叫交給主執行緒。回傳 false 表示送不出去（視窗已經關閉）。
pub type Dispatch = Box<dyn Fn(McpCall) -> bool + Send>;

pub struct Server {
    vision: bool,
    timeout: Duration,
    // 用 Mutex 包起來，這樣不管 dispatch 裡拿的東西是不是 Sync，Server 都能在多個執行緒共用。
    dispatch: Mutex<Dispatch>,
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn tool_result(id: &Value, text: String, is_error: bool) -> Value {
    rpc_result(id, json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
}

impl Server {
    pub fn new(vision: bool, timeout: Duration, dispatch: Dispatch) -> Self {
        Server { vision, timeout, dispatch: Mutex::new(dispatch) }
    }

    /// 處理一則訊息。request 回 `Some(response)`；notification（沒有 id）與 client 的 response（沒有 method）一律不回。
    /// `tools/call` 會等到主執行緒回覆或逾時，所以要在自己的執行緒裡呼叫。
    pub fn handle(&self, msg: Value) -> Option<Value> {
        if !msg.is_object() {
            return Some(rpc_error(&Value::Null, ERR_INVALID_REQUEST, "Invalid Request"));
        }
        let method = msg.get("method").and_then(Value::as_str)?;
        let id = msg.get("id").filter(|v| !v.is_null())?.clone();

        Some(match method {
            "initialize" => {
                // 只有工具、沒有版本相依的功能，client 要哪個版本就回哪個。
                let version = msg["params"]["protocolVersion"].as_str().unwrap_or(DEFAULT_PROTOCOL_VERSION);
                rpc_result(
                    &id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "web-sandbox", "version": env!("CARGO_PKG_VERSION") }
                    }),
                )
            }
            "ping" => rpc_result(&id, json!({})),
            "tools/list" => rpc_result(&id, json!({ "tools": tools::definitions(self.vision) })),
            "tools/call" => self.call_tool(&id, &msg["params"]),
            other => rpc_error(&id, ERR_METHOD_NOT_FOUND, &format!("不支援的方法：{other}")),
        })
    }

    fn call_tool(&self, id: &Value, params: &Value) -> Value {
        let name = params["name"].as_str().unwrap_or("");
        let Some(def) = tools::find(name, self.vision) else {
            return rpc_error(id, ERR_INVALID_PARAMS, &format!("未知的工具：{name}"));
        };
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(v) if v.is_object() => v.clone(),
            Some(_) => return rpc_error(id, ERR_INVALID_PARAMS, "arguments 必須是物件"),
        };

        let (tx, rx) = mpsc::channel();
        let call = McpCall { tool: def.name.to_string(), args, reply: tx };
        let sent = (self.dispatch.lock().unwrap_or_else(|e| e.into_inner()))(call);
        if !sent {
            return tool_result(id, "視窗已關閉，無法執行。".to_string(), true);
        }
        match rx.recv_timeout(self.timeout) {
            Ok(ToolOutcome::Text(t)) => tool_result(id, t, false),
            Ok(ToolOutcome::Error(e)) => tool_result(id, e, true),
            Ok(ToolOutcome::Image { data, text }) => rpc_result(
                id,
                json!({ "content": [{ "type": "image", "data": data, "mimeType": "image/png" }, { "type": "text", "text": text }], "isError": false }),
            ),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                tool_result(id, format!("{name} 逾時（超過 {} 秒沒有結果）。", self.timeout.as_secs()), true)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => tool_result(id, "視窗已關閉，沒有收到結果。".to_string(), true),
        }
    }
}

/// 一直讀 `input` 到 EOF 並把回應寫到 `output`。回傳時 stdin 已經關閉。
pub fn serve<R: BufRead, W: Write + Send + 'static>(server: Arc<Server>, input: R, output: W) {
    let (tx, rx) = mpsc::channel::<String>();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut out = output;
        for line in rx {
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
        let _ = done_tx.send(());
    });

    eprintln!("[mcp] 等待 client 透過 stdin 送出 MCP 訊息");
    for line in input.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[mcp] 讀取 stdin 失敗：{e}");
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                let _ = tx.send(rpc_error(&Value::Null, ERR_PARSE, "Parse error").to_string());
                continue;
            }
        };
        let (server, tx) = (server.clone(), tx.clone());
        std::thread::spawn(move || {
            if let Some(resp) = server.handle(msg) {
                let _ = tx.send(resp.to_string());
            }
        });
    }
    eprintln!("[mcp] stdin 已關閉，結束。");
    drop(tx);
    // 已排進佇列的回應給一點時間寫完；還在跑的工具呼叫不等了（client 已經走了）。
    let _ = done_rx.recv_timeout(Duration::from_secs(1));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn server_with(vision: bool, timeout: Duration, dispatch: Dispatch) -> Server {
        Server::new(vision, timeout, dispatch)
    }

    /// 視窗不在：dispatch 送不出去。
    fn closed_window(vision: bool) -> Server {
        server_with(vision, Duration::from_millis(200), Box::new(|_| false))
    }

    /// 主執行緒的替身：收到呼叫就回覆指定結果。
    fn answering(vision: bool, outcome: ToolOutcome) -> Server {
        server_with(
            vision,
            Duration::from_secs(2),
            Box::new(move |call| {
                let _ = call.reply.send(outcome.clone());
                true
            }),
        )
    }

    fn req(id: i64, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    #[test]
    fn initialize_echoes_protocol_version_and_advertises_tools_only() {
        let s = closed_window(false);
        let r = s.handle(req(1, "initialize", json!({ "protocolVersion": "2025-03-26" }))).unwrap();
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert!(r["result"]["capabilities"].get("resources").is_none());
    }

    #[test]
    fn initialize_without_version_uses_default() {
        let r = closed_window(false).handle(req(1, "initialize", json!({}))).unwrap();
        assert_eq!(r["result"]["protocolVersion"], DEFAULT_PROTOCOL_VERSION);
    }

    #[test]
    fn notifications_and_stray_responses_get_no_reply() {
        let s = closed_window(false);
        assert!(s.handle(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        assert!(s.handle(json!({ "jsonrpc": "2.0", "id": 9, "result": {} })).is_none());
    }

    #[test]
    fn ping_returns_empty_result() {
        let r = closed_window(false).handle(req(2, "ping", json!({}))).unwrap();
        assert_eq!(r["result"], json!({}));
    }

    #[test]
    fn tools_list_follows_the_vision_flag() {
        let names = |vision| -> Vec<String> {
            let r = closed_window(vision).handle(req(3, "tools/list", json!({}))).unwrap();
            r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
        };
        let plain = names(false);
        assert_eq!(plain.len(), 15);
        assert!(plain.iter().all(|n| n.starts_with("browser_")));
        assert!(plain.iter().any(|n| n == "browser_select_page"));
        assert!(!plain.iter().any(|n| n == "browser_screenshot"));
        assert!(names(true).iter().any(|n| n == "browser_screenshot"));
    }

    #[test]
    fn unknown_tool_and_hidden_vision_tool_are_invalid_params() {
        let s = closed_window(false);
        for name in ["no_such_tool", "browser_screenshot"] {
            let r = s.handle(req(4, "tools/call", json!({ "name": name, "arguments": {} }))).unwrap();
            assert_eq!(r["error"]["code"], ERR_INVALID_PARAMS, "{name}");
        }
    }

    #[test]
    fn arguments_must_be_an_object() {
        let r = closed_window(false)
            .handle(req(4, "tools/call", json!({ "name": "browser_snapshot", "arguments": [1] })))
            .unwrap();
        assert_eq!(r["error"]["code"], ERR_INVALID_PARAMS);
    }

    #[test]
    fn call_with_closed_window_is_a_tool_error() {
        let r = closed_window(false).handle(req(5, "tools/call", json!({ "name": "browser_snapshot" }))).unwrap();
        assert_eq!(r["id"], 5);
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn call_reaches_main_thread_with_name_and_arguments() {
        let seen = Arc::new(Mutex::new(None));
        let seen2 = seen.clone();
        let s = server_with(
            false,
            Duration::from_secs(2),
            Box::new(move |call| {
                *seen2.lock().unwrap() = Some((call.tool.clone(), call.args.clone()));
                let _ = call.reply.send(ToolOutcome::Text("ok".into()));
                true
            }),
        );
        let r = s
            .handle(req(6, "tools/call", json!({ "name": "browser_navigate", "arguments": { "url": "https://example.com" } })))
            .unwrap();
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(r["result"]["content"][0]["text"], "ok");
        let (tool, args) = seen.lock().unwrap().clone().unwrap();
        assert_eq!(tool, "browser_navigate");
        assert_eq!(args, json!({ "url": "https://example.com" }));
    }

    #[test]
    fn missing_arguments_become_an_empty_object() {
        let s = server_with(
            false,
            Duration::from_secs(2),
            Box::new(|call| {
                let _ = call.reply.send(ToolOutcome::Text(call.args.to_string()));
                true
            }),
        );
        let r = s.handle(req(7, "tools/call", json!({ "name": "browser_list_profiles" }))).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "{}");
    }

    #[test]
    fn tool_error_outcome_sets_is_error() {
        let r = answering(false, ToolOutcome::Error("沒有目標頁面".into()))
            .handle(req(8, "tools/call", json!({ "name": "browser_snapshot" })))
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(r["result"]["content"][0]["text"], "沒有目標頁面");
    }

    #[test]
    fn no_reply_times_out_as_tool_error() {
        // dispatch 收下呼叫但永遠不回覆（reply 被留著不放）。
        let keep = Arc::new(Mutex::new(Vec::new()));
        let keep2 = keep.clone();
        let s = server_with(
            false,
            Duration::from_millis(100),
            Box::new(move |call| {
                keep2.lock().unwrap().push(call);
                true
            }),
        );
        let r = s.handle(req(9, "tools/call", json!({ "name": "browser_snapshot" }))).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("逾時"));
    }

    #[test]
    fn dropped_reply_is_reported_instead_of_hanging() {
        let s = server_with(false, Duration::from_secs(5), Box::new(|_call| true));
        let r = s.handle(req(10, "tools/call", json!({ "name": "browser_snapshot" }))).unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn unknown_method_is_method_not_found() {
        let r = closed_window(false).handle(req(11, "resources/list", json!({}))).unwrap();
        assert_eq!(r["error"]["code"], ERR_METHOD_NOT_FOUND);
    }

    #[test]
    fn batch_array_is_rejected() {
        let r = closed_window(false).handle(json!([])).unwrap();
        assert_eq!(r["error"]["code"], ERR_INVALID_REQUEST);
    }

    /// 一個 Write 的替身：把寫出去的東西收集起來。
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn serve_writes_one_json_line_per_request_and_only_protocol_on_output() {
        let called = Arc::new(AtomicBool::new(false));
        let called2 = called.clone();
        let server = Arc::new(server_with(
            false,
            Duration::from_secs(2),
            Box::new(move |call| {
                called2.store(true, Ordering::SeqCst);
                let _ = call.reply.send(ToolOutcome::Text("done".into()));
                true
            }),
        ));
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "",
            "這不是 JSON",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"browser_list_profiles"}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
        ]
        .join("\n");
        let out = Capture::default();
        serve(server, std::io::Cursor::new(input), out.clone());

        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).expect("stdout 的每一行都必須是 JSON")).collect();
        // initialize、解析錯誤、tools/call、tools/list；通知與空行沒有回應。
        assert_eq!(lines.len(), 4, "{text}");
        assert!(called.load(Ordering::SeqCst));
        assert!(lines.iter().all(|l| l["jsonrpc"] == "2.0"));
        assert!(lines.iter().any(|l| l["error"]["code"] == ERR_PARSE && l["id"].is_null()));
        assert!(lines.iter().any(|l| l["id"] == 2 && l["result"]["content"][0]["text"] == "done"));
        assert!(lines.iter().any(|l| l["id"] == 3 && l["result"]["tools"].is_array()));
    }
}
