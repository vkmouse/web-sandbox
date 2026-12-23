//! 除錯用（只編進 debug 建置，且只在設了 WEB_SANDBOX_DEBUG 時啟動；release 建置沒有這個模組，
//! 因為 `/__cmd` 通道沒有任何驗證，絕對不能出現在正式版）：
//!  1. 測試頁面伺服器：所有 profile 連同一個 origin（127.0.0.1:PORT）。如果 profile 的 cookie /
//!     localStorage 沒有隔離，第二個 profile 會讀到第一個寫的值；頁面把結果直接顯示出來，
//!     並回報 `window.ipc` 的狀態（頁面不應該碰得到指令通道）。
//!  2. 除錯通道：`/__cmd?json=...`（`&src=overlay` 模擬彈出層）與 `/__dump`，讓測試可以從終端機觸發指令。
use crate::api::ipc::{parse_command, Source, UserEvent};
use crate::domain::models::{Bookmark, Data, Profile};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};
use tao::event_loop::EventLoopProxy;

pub const PORT: u16 = 17800;
const COOKIE: &str = "sandbox_who";

static PROXY: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

/// 啟動測試頁面伺服器與除錯通道。連接埠被佔用等原因 bind 失敗時只印訊息、不啟用通道，程式照常執行。
pub fn start(proxy: EventLoopProxy<UserEvent>) {
    let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[debug] 無法在 127.0.0.1:{PORT} 啟動測試頁面伺服器與除錯通道（{e}），已停用，程式照常執行。");
            return;
        }
    };
    let _ = PROXY.set(Mutex::new(proxy));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || handle(stream));
        }
    });
}

fn page_url(who: &str, page: &str) -> String {
    let q = url::form_urlencoded::Serializer::new(String::new()).append_pair("who", who).append_pair("page", page).finish();
    format!("http://127.0.0.1:{PORT}/?{q}")
}

/// 除錯模式的初始資料：4 個 profile、6 個 bookmark，全部指向測試頁面。
pub fn seed_data() -> Data {
    let p = |id, name: &str| Profile::new(id, name);
    let b = |id, name: &str, who: &str, profile_id| Bookmark { id, name: name.into(), url: page_url(who, name), profile_id, alias: String::new() };
    Data {
        next_id: 20,
        profiles: vec![p(1, "Work"), p(2, "Personal"), p(3, "Test"), p(4, "Shop")],
        bookmarks: vec![
            b(10, "Mail", "Work", 1),
            b(11, "Calendar", "Work", 1),
            b(12, "Video", "Personal", 2),
            b(13, "Docs", "Personal", 2),
            b(14, "Dashboard", "Test", 3),
            b(15, "Cart", "Shop", 4),
        ],
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn parse_cookie(request: &str) -> Option<String> {
    let line = request.lines().find(|l| l.to_lowercase().starts_with("cookie:"))?;
    let value = line.split_once(':')?.1;
    value.split(';').find_map(|kv| kv.trim().strip_prefix(&format!("{COOKIE}=")).map(|v| v.to_string()))
}

/// 回傳（頁面 HTML，需要設定的 Set-Cookie 值）。
fn render_page(who: &str, page: &str, cookie: Option<&str>) -> (String, Option<String>) {
    let (cookie_line, set_cookie) = match cookie {
        Some(v) => (format!("cookie: existing {}", esc(v)), None),
        None => (
            format!("cookie: first visit (wrote {})", esc(who)),
            Some(format!("{COOKIE}={}; Path=/; Max-Age=31536000", who.replace([';', ' ', ',', '\r', '\n'], "_"))),
        ),
    };
    let hue = who.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let who_js = serde_json::to_string(who).unwrap_or_else(|_| "\"?\"".into()).replace('<', "\\u003c");
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{page}</title>\
<style>body{{margin:0;padding:14px;font:14px/1.6 system-ui,sans-serif;background:hsl({hue},35%,22%);color:#fff}}\
h1{{margin:0 0 6px;font-size:20px}}code{{background:rgba(0,0,0,.35);padding:1px 6px;border-radius:3px}}</style></head>\
<body><h1>{page}</h1><div>profile: <code>{who_html}</code></div><div>{cookie_line}</div>\
<div id=\"ls\">localStorage: ...</div><div id=\"ipc\">window.ipc: ...</div><div id=\"ipc2\">ipc.postMessage: ...</div>\
<script>var who={who_js};var v=localStorage.getItem('sandbox_ls');\
var t=v===null?(localStorage.setItem('sandbox_ls',who),'first visit (wrote '+who+')'):'existing '+v;\
document.getElementById('ls').textContent='localStorage: '+t;\
document.getElementById('ipc').textContent='window.ipc: '+typeof window.ipc;\
var r;try{{window.ipc.postMessage(JSON.stringify({{cmd:'confirm'}}));r='no error (sent?)';}}catch(e){{r='throws: '+e;}}\
document.getElementById('ipc2').textContent='ipc.postMessage: '+r;</script></body></html>",
        page = esc(page),
        who_html = esc(who),
    );
    (body, set_cookie)
}

fn respond(s: &mut TcpStream, status: &str, content_type: &str, extra: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body.as_bytes());
}

fn debug_control(path: &str, query: &str) -> Option<String> {
    let proxy = PROXY.get()?;
    let send = |ev: UserEvent| proxy.lock().map(|p| p.send_event(ev).is_ok()).unwrap_or(false);
    match path {
        "/__dump" => Some(format!("dump sent: {}", send(UserEvent::Dump))),
        "/__cmd" => {
            let (mut json, mut src) = (String::new(), Source::Shell);
            for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
                match k.as_ref() {
                    "json" => json = v.to_string(),
                    "src" if v == "overlay" => src = Source::Overlay,
                    _ => {}
                }
            }
            Some(match parse_command(&json) {
                Ok(cmd) => format!("cmd sent: {}", send(UserEvent::Ipc(src, cmd))),
                Err(e) => format!("bad cmd: {e}"),
            })
        }
        _ => None,
    }
}

fn handle(mut s: TcpStream) {
    let mut buf = [0u8; 8192];
    let n = s.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let target = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path.starts_with("/favicon") {
        return respond(&mut s, "404 Not Found", "text/plain", "", "");
    }
    // 匯出／匯入會開 /robots.txt；不能回傳測試頁面，否則它會寫入自己的 cookie 與 localStorage。
    if path == "/robots.txt" {
        return respond(&mut s, "200 OK", "text/plain", "", "");
    }
    if let Some(msg) = debug_control(path, query) {
        return respond(&mut s, "200 OK", "text/plain; charset=utf-8", "", &msg);
    }
    let (mut who, mut page) = ("?".to_string(), "Home".to_string());
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "who" => who = v.to_string(),
            "page" => page = v.to_string(),
            _ => {}
        }
    }
    let (body, set_cookie) = render_page(&who, &page, parse_cookie(&req).as_deref());
    let extra = set_cookie.map(|c| format!("Set-Cookie: {c}\r\n")).unwrap_or_default();
    respond(&mut s, "200 OK", "text/html; charset=utf-8", &extra, &body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_is_read_from_header_ignoring_case_and_other_cookies() {
        let req = "GET / HTTP/1.1\r\nHost: x\r\ncookie: a=1; sandbox_who=Work; b=2\r\n\r\n";
        assert_eq!(parse_cookie(req).as_deref(), Some("Work"));
        assert_eq!(parse_cookie("GET / HTTP/1.1\r\nCookie: a=1\r\n\r\n"), None);
        assert_eq!(parse_cookie("GET / HTTP/1.1\r\n\r\n"), None);
    }

    #[test]
    fn first_visit_sets_cookie_and_returning_visit_does_not() {
        let (body, set) = render_page("Work", "Home", None);
        assert!(body.contains("cookie: first visit (wrote Work)"));
        assert!(set.unwrap().starts_with("sandbox_who=Work;"));
        let (body, set) = render_page("Personal", "Home", Some("Work"));
        assert!(body.contains("cookie: existing Work"), "已有 cookie 時顯示舊值，不被新的 who 覆蓋");
        assert!(set.is_none());
    }

    #[test]
    fn page_escapes_hostile_input() {
        let (body, _) = render_page("<script>alert(1)</script>\";", "<b>", None);
        assert!(!body.contains("<script>alert(1)</script>"));
        assert!(!body.contains("<b>"));
    }

    #[test]
    fn set_cookie_value_cannot_inject_attributes() {
        let (_, set) = render_page("a; Path=/evil", "Home", None);
        let v = set.unwrap();
        let first = v.split(';').next().unwrap();
        assert_eq!(first, "sandbox_who=a__Path=/evil");
    }

    #[test]
    fn seed_data_is_consistent() {
        let d = seed_data();
        assert!(d.bookmarks.iter().all(|b| d.profiles.iter().any(|p| p.id == b.profile_id)));
        assert!(d.bookmarks.iter().all(|b| b.url.starts_with(&format!("http://127.0.0.1:{PORT}/"))));
        let max = d.profiles.iter().map(|p| p.id).chain(d.bookmarks.iter().map(|b| b.id)).max().unwrap();
        assert!(d.next_id >= max);
    }
}
