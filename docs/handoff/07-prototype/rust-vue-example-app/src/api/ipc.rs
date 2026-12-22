use serde::Deserialize;
use tao::event_loop::EventLoopProxy;
use wry::http::Request;

/// 指令是從哪個 WebView 送來的。頁面 WebView 完全沒有指令通道，所以這裡只有兩種來源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Shell,
    Overlay,
}

/// 前端只能送「意圖」；驗證、存檔、改版面都由 Rust 決定。
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Cmd {
    Ready,
    // —— 只有主介面（shell）能送 ——
    SetLayout { count: usize },
    FocusPane { index: usize },
    OpenBookmark { id: u32 },
    OpenAddBookmark,
    OpenBookmarkMenu { id: u32, x: f64, y: f64 },
    OpenProfiles,
    // —— 只有彈出層（overlay）能送 ——
    OpenEditBookmark { id: u32 },
    AskDeleteBookmark { id: u32 },
    AskDeleteProfile { id: u32 },
    SaveBookmark { id: Option<u32>, name: String, url: String, profile_id: Option<u32> },
    AddProfile { name: String },
    Confirm,
    CloseOverlay,
}

impl Cmd {
    pub fn allowed_from(&self, src: Source) -> bool {
        use Cmd::*;
        match self {
            Ready => true,
            SetLayout { .. } | FocusPane { .. } | OpenBookmark { .. } | OpenAddBookmark | OpenBookmarkMenu { .. } | OpenProfiles => {
                src == Source::Shell
            }
            OpenEditBookmark { .. }
            | AskDeleteBookmark { .. }
            | AskDeleteProfile { .. }
            | SaveBookmark { .. }
            | AddProfile { .. }
            | Confirm
            | CloseOverlay => src == Source::Overlay,
        }
    }
}

/// 送進主迴圈的事件：WebView 只能在建立它的執行緒操作，所以 handler 一律轉交主迴圈。
#[derive(Debug)]
pub enum UserEvent {
    Ipc(Source, Cmd),
    PageUrl(u32, String),
    PageFocus(u32),
    Dump,
}

pub fn make_ipc_handler(source: Source, proxy: EventLoopProxy<UserEvent>) -> impl Fn(Request<String>) + 'static {
    move |request: Request<String>| {
        let body = request.body();
        match serde_json::from_str::<Cmd>(body) {
            Ok(cmd) => {
                let _ = proxy.send_event(UserEvent::Ipc(source, cmd));
            }
            Err(e) => eprintln!("[ipc] 無法解析訊息: {body} ({e})"),
        }
    }
}
