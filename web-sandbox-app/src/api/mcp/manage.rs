//! 主執行緒上的工具分派：檢查參數、改 `Workspace` 的狀態。不碰 WebView，所以可以直接單元測試；
//! 回傳的 `Effects` 由 `api/host_mcp.rs` 套用。
//!
//! 需要等頁面的工具回傳 `Job`，由 `service/automation/waits.rs` 推進。
use super::ToolOutcome;
use crate::infra::page_runtime;
use crate::infra::native::Native;
use crate::service::automation::{address, keys, waits::Job};
use crate::service::workspace::{Effects, Workspace};
use serde_json::{json, Value};

#[derive(Debug, PartialEq)]
pub enum Step {
    /// 立刻回覆；`Effects` 要套到畫面上。
    Done(ToolOutcome, Effects),
    /// 要對目標頁面做事、等結果。`Effects` 要先套到畫面上。
    Page { page: u32, job: Job, fx: Effects },
}

/// `busy`：匯出／匯入進行中，所有工具都回「忙碌中」。
pub fn dispatch(ws: &mut Workspace, tool: &str, args: &Value, busy: bool) -> Step {
    let fail = |e| Step::Done(ToolOutcome::Error(e), Effects::default());
    if busy {
        return fail("忙碌中：正在匯出或匯入 profile，請稍後再試。".to_string());
    }
    let managed = matches!(tool, "browser_list_profiles" | "browser_list_pages" | "browser_select_page" | "browser_set_layout");
    if managed {
        return match run(ws, tool, args) {
            Ok((text, fx)) => Step::Done(ToolOutcome::Text(text), fx),
            Err(e) => fail(e),
        };
    }
    match page_step(ws, tool, args) {
        Ok(step) => step,
        Err(e) => fail(e),
    }
}

fn page_step(ws: &mut Workspace, tool: &str, args: &Value) -> Result<Step, String> {
    let page = ws.mcp_target()?;
    let mut job = page_job(tool, args)?;
    let mut fx = Effects::default();
    if matches!(job, Job::Key { .. } | Job::Shot { .. } | Job::ClickAt { .. }) && ws.overlay().is_some() {
        return Err("忙碌中：使用者正開著設定面板，請稍後再試。".to_string());
    }
    if matches!(job, Job::Shot { .. } | Job::ClickAt { .. }) {
        fx = ws.reveal_target()?;
        if let Job::Shot { delayed } = &mut job {
            *delayed = fx.relayout;
        }
    }
    Ok(Step::Page { page, job, fx })
}

fn page_job(tool: &str, args: &Value) -> Result<Job, String> {
    let snapshot = flag(args, "snapshot")?.then(|| snapshot_script(40_000, None, None));
    let element = optional_id(args, "ref")?;
    let need_ref = || element.ok_or_else(|| "缺少 ref".to_string());
    Ok(match tool {
        "browser_navigate" => Job::Navigate { url: address::normalize(&string(args, "url")?)?, snapshot },
        "browser_go_back" => Job::Back { script: "history.back()".to_string(), snapshot },
        "browser_reload" => Job::Reload { snapshot },
        "browser_snapshot" => Job::Read {
            script: snapshot_script(
                max_chars(args, 40_000)?,
                optional_id(args, "depth")?,
                optional_id(args, "target")?,
            ),
        },
        "browser_find" => {
            let query = string(args, "query")?;
            if query.is_empty() || query.chars().count() > 200 {
                return Err("query 要有 1 到 200 個字".to_string());
            }
            let max = optional_id(args, "max_results")?.unwrap_or(10).clamp(1, 30);
            Job::Read { script: page_runtime::call("find", json!({ "query": query, "max_results": max })) }
        }
        "browser_get_text" => Job::Read {
            script: page_runtime::call("get_text", json!({ "ref": element, "max_chars": max_chars(args, 20_000)? })),
        },
        "browser_click" => Job::Act { script: page_runtime::call("click", json!({ "ref": need_ref()? })), snapshot },
        "browser_type_text" => Job::Act {
            script: page_runtime::call(
                "type_text",
                json!({ "ref": need_ref()?, "text": string(args, "text")?, "submit": flag(args, "submit")? }),
            ),
            snapshot,
        },
        "browser_scroll" => {
            let direction = match args.get("direction") {
                None | Some(Value::Null) => "down".to_string(),
                _ => string(args, "direction")?,
            };
            if !["down", "up", "top", "bottom"].contains(&direction.as_str()) {
                return Err("direction 必須是 down、up、top 或 bottom".to_string());
            }
            Job::Act { script: page_runtime::call("scroll", json!({ "ref": element, "direction": direction })), snapshot }
        }
        "browser_wait_for" => wait_job(args)?,
        "browser_press_key" => Job::Key {
            prepare: page_runtime::call("focus", json!({ "ref": element })),
            action: Native::Key(keys::parse(&string(args, "key")?)?),
            snapshot,
        },
        "browser_screenshot" => Job::Shot { delayed: false },
        "browser_click_at" => {
            let at = |k: &str| args.get(k).and_then(Value::as_f64).ok_or_else(|| format!("{k} 必須是數字"));
            Job::ClickAt { x: at("x")?, y: at("y")? }
        }
        _ => return Err(format!("{tool} 尚未實作（進度見 docs/handoff/06-review/progress-mcp.md）。")),
    })
}

fn wait_job(args: &Value) -> Result<Job, String> {
    let given: Vec<&str> = ["text", "text_gone", "seconds"].into_iter().filter(|k| args.get(*k).is_some_and(|v| !v.is_null())).collect();
    let [key] = given[..] else { return Err("text、text_gone、seconds 要剛好給一個".to_string()) };
    let number = |k: &str, default: f64| match args.get(k) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|n| *n >= 0.0).map(|n| n.min(60.0)).ok_or_else(|| format!("{k} 必須是非負的數字")),
    };
    if key == "seconds" {
        return Ok(Job::Sleep { seconds: number("seconds", 0.0)? });
    }
    let text = string(args, key)?;
    if text.is_empty() {
        return Err(format!("{key} 不可以是空的"));
    }
    let gone = key == "text_gone";
    Ok(Job::Until {
        script: page_runtime::call("has", json!({ "text": text, "gone": gone })),
        seconds: number("timeout", 10.0)?,
        what: format!("{}文字 {}", if gone { "消失的" } else { "出現的" }, json!(text)),
    })
}

fn snapshot_script(max_chars: u32, depth: Option<u32>, target: Option<u32>) -> String {
    page_runtime::call("snapshot", json!({ "max_chars": max_chars, "depth": depth, "target": target }))
}

fn max_chars(args: &Value, default: u32) -> Result<u32, String> {
    Ok(optional_id(args, "max_chars")?.unwrap_or(default).clamp(1, 100_000))
}

fn string(args: &Value, key: &str) -> Result<String, String> {
    args.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{key} 必須是字串"))
}

fn flag(args: &Value, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| format!("{key} 必須是 true 或 false")),
    }
}

fn run(ws: &mut Workspace, tool: &str, args: &Value) -> Result<(String, Effects), String> {
    match tool {
        "browser_list_profiles" => Ok((ws.profile_list().to_string(), Effects::default())),
        "browser_list_pages" => {
            let pages = ws.page_list(optional_id(args, "profile_id")?)?;
            Ok((pages.to_string(), Effects::default()))
        }
        "browser_select_page" => {
            let id = optional_id(args, "bookmark_id")?.ok_or("缺少 bookmark_id")?;
            let pane = match optional_id(args, "pane")? {
                None => None,
                Some(n @ 1..=4) => Some(n as usize - 1),
                Some(n) => return Err(format!("pane 必須是 1 到 4，收到 {n}")),
            };
            let fx = ws.select_page(id, pane)?;
            let place = ws.pane_of(id).map_or("背景".to_string(), |i| format!("第 {} 格", i + 1));
            Ok((format!("目標頁面：bookmark_id {id}（{place}）。"), fx))
        }
        "browser_set_layout" => {
            let count = match optional_id(args, "count")? {
                Some(n @ (1 | 2 | 4)) => n as usize,
                _ => return Err("count 必須是 1、2 或 4".to_string()),
            };
            let fx = ws.set_layout(count);
            Ok((format!("版面已切換成 {count} 格。"), fx))
        }
        _ => Err(format!("未知的工具：{tool}")),
    }
}

/// 讀一個非負整數參數；沒給或是 null 回 `None`，型別或範圍不對回錯誤。
fn optional_id(args: &Value, key: &str) -> Result<Option<u32>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).map(Some).ok_or_else(|| format!("{key} 必須是非負整數，收到 {v}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::{Data, Profile};
    use crate::service::store::Store;

    /// 一個 profile、一個 bookmark（id 11）。
    fn ws() -> Workspace {
        let mut store = Store::in_memory(Data { next_id: 10, ..Data::default() });
        store.data.profiles = vec![Profile::new(1, "Work")];
        store.save_bookmark(None, "Mail", "https://mail.example.com", Some(1), None).unwrap();
        Workspace::new(store, (1100.0, 700.0))
    }

    fn error(ws: &mut Workspace, tool: &str, args: Value) -> String {
        match dispatch(ws, tool, &args, false) {
            Step::Done(ToolOutcome::Error(e), fx) => {
                assert_eq!(fx, Effects::default());
                e
            }
            other => panic!("應該失敗：{other:?}"),
        }
    }

    #[test]
    fn select_page_counts_panes_from_one() {
        let mut w = ws();
        w.set_layout(2);
        let Step::Done(out, fx) = dispatch(&mut w, "browser_select_page", &json!({ "bookmark_id": 11, "pane": 2 }), false) else {
            panic!("管理工具應該立刻回覆");
        };
        assert!(matches!(out, ToolOutcome::Text(_)));
        assert_eq!(fx.add_page, Some(11));
        assert_eq!(w.pane_of(11), Some(1));
    }

    #[test]
    fn bad_arguments_are_rejected() {
        let mut w = ws();
        for args in [
            json!({}),
            json!({ "bookmark_id": "11" }),
            json!({ "bookmark_id": -1 }),
            json!({ "bookmark_id": 4294967307u64 }),
            json!({ "bookmark_id": 11, "pane": 0 }),
            json!({ "bookmark_id": 11, "pane": 5 }),
            json!({ "bookmark_id": 11, "pane": 1.5 }),
        ] {
            error(&mut w, "browser_select_page", args);
        }
        error(&mut w, "browser_set_layout", json!({ "count": 3 }));
        error(&mut w, "browser_set_layout", json!({}));
        error(&mut w, "browser_list_pages", json!({ "profile_id": "1" }));
        assert!(w.mcp_target().is_err());
    }

    #[test]
    fn page_tools_need_a_target_first() {
        let mut w = ws();
        assert!(error(&mut w, "browser_snapshot", json!({})).contains("沒有目標頁面"));
        dispatch(&mut w, "browser_select_page", &json!({ "bookmark_id": 11 }), false);
        assert!(matches!(dispatch(&mut w, "browser_snapshot", &json!({}), false), Step::Page { page: 11, job: Job::Read { .. }, .. }));
        assert!(error(&mut w, "browser_press_key", json!({ "key": "Nope" })).contains("看不懂"));
    }

    #[test]
    fn page_tool_arguments_are_checked() {
        let mut w = ws();
        dispatch(&mut w, "browser_select_page", &json!({ "bookmark_id": 11 }), false);
        for (tool, args) in [
            ("browser_navigate", json!({ "url": "file:///etc/passwd" })),
            ("browser_navigate", json!({})),
            ("browser_click", json!({})),
            ("browser_type_text", json!({ "ref": 1 })),
            ("browser_scroll", json!({ "direction": "left" })),
            ("browser_wait_for", json!({})),
            ("browser_wait_for", json!({ "text": "a", "seconds": 1 })),
            ("browser_find", json!({ "query": "" })),
            ("browser_snapshot", json!({ "max_chars": "x" })),
        ] {
            error(&mut w, tool, args);
        }
        let step = dispatch(&mut w, "browser_wait_for", &json!({ "seconds": 999 }), false);
        assert_eq!(step, Step::Page { page: 11, job: Job::Sleep { seconds: 60.0 }, fx: Effects::default() });
        // bookmark 存的網址不因導覽而改變。
        dispatch(&mut w, "browser_navigate", &json!({ "url": "other.example.com" }), false);
        assert_eq!(w.store.bookmark(11).unwrap().url, "https://mail.example.com");
    }

    #[test]
    fn everything_is_busy_during_export_or_import() {
        let mut w = ws();
        let Step::Done(out, fx) = dispatch(&mut w, "browser_select_page", &json!({ "bookmark_id": 11 }), true) else {
            panic!("忙碌時應該立刻回覆");
        };
        assert!(matches!(out, ToolOutcome::Error(e) if e.contains("忙碌中")));
        assert_eq!(fx, Effects::default());
        assert!(w.mcp_target().is_err());
    }
}
