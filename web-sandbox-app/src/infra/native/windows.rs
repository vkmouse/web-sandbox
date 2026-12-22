//! WebView2 的 DevTools 協定。**尚未在 Windows 編譯或實測過。**
use super::{Image, Measure, MAX_EDGE};
use crate::api::ipc::UserEvent;
use crate::service::automation::keys::KeySpec;
use base64::Engine;
use serde_json::{json, Value};
use tao::event_loop::EventLoopProxy;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::core::HSTRING;
use wry::{WebView, WebViewExtWindows};

fn cdp(wv: &WebView, method: &str, params: Value, done: impl FnOnce(Result<String, String>) + 'static) {
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |code, result| {
        done(code.map(|_| result).map_err(|e| e.to_string()));
        Ok(())
    }));
    // SAFETY: 參數字串在呼叫期間有效；只在主執行緒呼叫。
    // 呼叫本身失敗時 handler 不會執行，工具會在期限到時回錯誤。
    let _ = unsafe { wv.webview().CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &handler) };
}

/// 一連串指令照順序送出，最後一個完成時回報（格式同頁面腳本的回傳值）。
fn sequence(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, mut calls: Vec<(&str, Value)>, message: &str) {
    let Some((method, last)) = calls.pop() else { return };
    for (method, params) in calls {
        cdp(wv, method, params, |_| {});
    }
    let (proxy, message) = (proxy.clone(), message.to_string());
    cdp(wv, method, last, move |r| {
        let body = match r {
            Ok(_) => json!({ "ok": true, "text": message }),
            Err(e) => json!({ "ok": false, "text": e }),
        };
        let _ = proxy.send_event(UserEvent::McpScript(token, Value::String(body.to_string()).to_string()));
    });
}

pub fn press(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, k: &KeySpec) {
    let base = json!({ "key": k.key, "code": k.code, "windowsVirtualKeyCode": k.vk, "modifiers": k.modifiers });
    let mut down = base.clone();
    down["type"] = json!(if k.text.is_empty() { "rawKeyDown" } else { "keyDown" });
    down["text"] = json!(k.text);
    let mut up = base;
    up["type"] = json!("keyUp");
    let calls = vec![("Input.dispatchKeyEvent", down), ("Input.dispatchKeyEvent", up)];
    sequence(wv, proxy, token, calls, &format!("已按下 {}。", k.key));
}

pub fn click(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, x: f64, y: f64) {
    let event = |kind: &str| ("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }));
    let calls = vec![event("mouseMoved"), event("mousePressed"), event("mouseReleased")];
    sequence(wv, proxy, token, calls, "已點擊。");
}

pub fn capture(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, m: &Measure) {
    let scale = (MAX_EDGE / (m.w.max(m.h) * m.dpr)).min(1.0);
    let params = json!({ "format": "png", "clip": { "x": m.sx, "y": m.sy, "width": m.w, "height": m.h, "scale": scale } });
    let proxy = proxy.clone();
    cdp(wv, "Page.captureScreenshot", params, move |r| {
        let image = r.and_then(|body| decode(&body));
        let _ = proxy.send_event(UserEvent::McpImage(token, image));
    });
}

/// 從回傳的 PNG 檔頭讀出實際大小。
fn decode(body: &str) -> Result<Image, String> {
    let fail = || "截圖失敗：回傳內容看不懂".to_string();
    let v: Value = serde_json::from_str(body).map_err(|_| fail())?;
    let data = v["data"].as_str().ok_or_else(fail)?.to_string();
    let head = data.get(..32).ok_or_else(fail)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(head).map_err(|_| fail())?;
    let number = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Ok(Image { width: number(16), height: number(20), data })
}
