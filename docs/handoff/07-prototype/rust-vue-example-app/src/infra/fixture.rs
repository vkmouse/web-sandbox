//! 測試用的本機 HTTP 頁面（只在 PoC 用，真正的瀏覽器不需要）。
//!
//! 每個 profile 都連到同一個 origin（127.0.0.1:PORT）。如果 profile 的 cookie / localStorage
//! 沒有隔離，第二個 profile 會讀到第一個 profile 寫下的值；頁面會把「第一次寫入」或「讀到舊值」
//! 直接顯示出來，並回報 `window.ipc` 是否存在（頁面不應該碰到指令通道）。
use crate::api::ipc::{Cmd, Source, UserEvent};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};
use tao::event_loop::EventLoopProxy;

pub const PORT: u16 = 17800;

/// 只有設了 POC_DEBUG 才有：讓測試可以從終端機觸發指令（例如右鍵選單）與倾印畫面狀態。
static DEBUG_PROXY: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

pub fn start(debug_proxy: Option<EventLoopProxy<UserEvent>>) {
    if let Some(p) = debug_proxy {
        let _ = DEBUG_PROXY.set(Mutex::new(p));
    }
    let listener = TcpListener::bind(("127.0.0.1", PORT)).expect("無法啟動測試頁面伺服器");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || handle(stream));
        }
    });
}

fn debug_control(target: &str) -> Option<String> {
    let proxy = DEBUG_PROXY.get()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let send = |ev: UserEvent| proxy.lock().map(|p| p.send_event(ev).is_ok()).unwrap_or(false);
    match path {
        "/__dump" => Some(format!("dump sent: {}", send(UserEvent::Dump))),
        "/__cmd" => {
            let mut json = String::new();
            let mut src = Source::Shell;
            for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
                match k.as_ref() {
                    "json" => json = v.to_string(),
                    "src" if v == "overlay" => src = Source::Overlay,
                    _ => {}
                }
            }
            Some(match serde_json::from_str::<Cmd>(&json) {
                Ok(cmd) => format!("cmd sent: {}", send(UserEvent::Ipc(src, cmd))),
                Err(e) => format!("bad cmd: {e}"),
            })
        }
        _ => None,
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn handle(mut s: TcpStream) {
    let mut buf = [0u8; 8192];
    let n = s.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let first = req.lines().next().unwrap_or("");
    let target = first.split_whitespace().nth(1).unwrap_or("/");
    if target.starts_with("/favicon") {
        let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    if let Some(msg) = debug_control(target) {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", msg.len());
        let _ = s.write_all(head.as_bytes());
        let _ = s.write_all(msg.as_bytes());
        return;
    }
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut who = String::from("?");
    let mut page = String::from("Home");
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "who" => who = v.to_string(),
            "page" => page = v.to_string(),
            _ => {}
        }
    }
    let cookie = req
        .lines()
        .find(|l| l.to_lowercase().starts_with("cookie:"))
        .and_then(|l| l.split(';').find_map(|kv| kv.trim().trim_start_matches("Cookie:").trim().strip_prefix("poc_who=")))
        .map(|v| v.to_string());
    let (cookie_line, set_cookie) = match &cookie {
        Some(v) => (format!("cookie: existing {}", esc(v)), String::new()),
        None => (
            format!("cookie: first visit (wrote {})", esc(&who)),
            format!("Set-Cookie: poc_who={}; Path=/; Max-Age=31536000\r\n", who.replace([';', ' ', ',', '\r', '\n'], "_")),
        ),
    };
    let hue = who.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{page}</title>\
<style>body{{margin:0;padding:14px;font:14px/1.6 system-ui,sans-serif;background:hsl({hue},35%,22%);color:#fff}}\
h1{{margin:0 0 6px;font-size:20px}}code{{background:rgba(0,0,0,.35);padding:1px 6px;border-radius:3px}}</style></head>\
<body><h1>{page}</h1><div>profile: <code>{who}</code></div><div id=\"ck\">{cookie_line}</div>\
<div id=\"ls\">localStorage: ...</div><div id=\"ipc\">window.ipc: ...</div><div id=\"ipc2\">ipc.postMessage: ...</div>\
<script>var who={who_js};var v=localStorage.getItem('poc_ls');\
var t=v===null?(localStorage.setItem('poc_ls',who),'first visit (wrote '+who+')'):'existing '+v;\
document.getElementById('ls').textContent='localStorage: '+t;\
document.getElementById('ipc').textContent='window.ipc: '+typeof window.ipc;\
var r2;try{{window.ipc.postMessage(JSON.stringify({{cmd:'confirm'}}));r2='no error (sent?)';}}catch(e){{r2='throws: '+e;}}\
document.getElementById('ipc2').textContent='ipc.postMessage: '+r2;</script></body></html>",
        page = esc(&page),
        who = esc(&who),
        cookie_line = cookie_line,
        hue = hue,
        who_js = serde_json::to_string(&who).unwrap_or_else(|_| "\"?\"".into()).replace('<', "\\u003c"),
    );
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{}Connection: close\r\n\r\n",
        body.len(),
        set_cookie
    );
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body.as_bytes());
}
