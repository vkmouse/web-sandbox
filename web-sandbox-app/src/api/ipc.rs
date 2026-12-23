use crate::api::mcp::McpCall;
use crate::infra::debug::dlog;
use crate::service::layout::Direction;
use crate::service::workspace::Tab;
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Cmd {
    /// 前端載入完成，要求推送第一份狀態。
    Ready,
    // —— 只有主介面（shell）能送 ——
    SetLayout { count: usize },
    FocusPane { index: usize },
    OpenBookmark { id: u32 },
    CloseBookmark { id: u32 },
    /// 側邊欄拖曳排序：一次送完整的新順序。
    ReorderBookmarks { ids: Vec<u32> },
    ToggleSidebar,
    /// 點網址列開始輸入：選取該窗格，鍵盤焦點留在主介面（不交給頁面）。
    FocusAddress { index: usize },
    /// 網址列按 Enter：讓該窗格前往 `url`。
    NavigatePane { index: usize, url: String },
    // —— 自繪標題列（只有主介面能送）——
    WindowDrag,
    WindowResize { edge: ResizeEdge },
    WindowMinimize,
    WindowToggleMaximize,
    WindowClose,
    // —— 主介面（左側 ⚙）與彈出層（切換分類、取消草稿）都能送 ——
    OpenManage { tab: Tab },
    // —— 只有彈出層（overlay）能送 ——
    OpenAddBookmark,
    OpenAddProfile,
    OpenEditBookmark { id: u32 },
    OpenEditProfile { id: u32 },
    AskDeleteBookmark { id: u32 },
    AskDeleteProfile { id: u32 },
    SaveBookmark { id: Option<u32>, name: String, url: String, profile_id: Option<u32>, alias: Option<String> },
    AddProfile { name: String },
    RenameProfile { id: u32, name: String },
    Confirm,
    CloseOverlay,
    ExportProfile { id: u32 },
    ImportProfile,
    /// 取消進行中的匯出／匯入。
    CancelTransfer,
}

/// 標題列上緣的縮放把手。其他邊由系統（Windows）或視窗邊距（Linux）處理。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResizeEdge {
    North,
    NorthWest,
    NorthEast,
}

impl Cmd {
    pub fn allowed_from(&self, src: Source) -> bool {
        use Cmd::*;
        match self {
            Ready | OpenManage { .. } => true,
            SetLayout { .. } | FocusPane { .. } | OpenBookmark { .. } | CloseBookmark { .. } | ReorderBookmarks { .. }
            | ToggleSidebar
            | FocusAddress { .. } | NavigatePane { .. } => src == Source::Shell,
            WindowDrag | WindowResize { .. } | WindowMinimize | WindowToggleMaximize | WindowClose => src == Source::Shell,
            OpenAddBookmark
            | OpenAddProfile
            | OpenEditBookmark { .. }
            | OpenEditProfile { .. }
            | AskDeleteBookmark { .. }
            | AskDeleteProfile { .. }
            | SaveBookmark { .. }
            | AddProfile { .. }
            | RenameProfile { .. }
            | Confirm
            | CloseOverlay
            | ExportProfile { .. }
            | ImportProfile
            | CancelTransfer => src == Source::Overlay,
        }
    }

    /// 匯出／匯入進行中仍會處理的指令：不碰資料的版面操作，加上取消（關閉面板也視為取消）。
    /// 其餘一律忽略，否則使用者可以在作業中途刪掉或改動正在處理的 profile。
    pub fn allowed_during_transfer(&self) -> bool {
        use Cmd::*;
        matches!(self, Ready | ToggleSidebar | SetLayout { .. } | FocusPane { .. } | CancelTransfer | CloseOverlay
            | WindowDrag | WindowResize { .. } | WindowMinimize | WindowToggleMaximize | WindowClose)
    }
}

pub fn parse_command(body: &str) -> Result<Cmd, serde_json::Error> {
    serde_json::from_str(body)
}

/// 送進主迴圈的事件：WebView 只能在建立它的執行緒操作，所以 handler 一律轉交主迴圈。
#[derive(Debug)]
pub enum UserEvent {
    Ipc(Source, Cmd),
    /// 標題列的 ✕：由主迴圈結束程式。
    CloseWindow,
    PageUrl(u32, String),
    /// 頁面送出導覽請求。
    PageNavigating(u32),
    /// 頁面收到回應、開始載入內容。
    PageCommitted(u32),
    /// MCP 工具在頁面執行的腳本回來了：（代號, 回傳值的 JSON）。
    McpScript(u64, String),
    McpImage(u64, Result<crate::infra::native::Image, String>),
    /// 頁面要開新視窗（只有 `--mcp` 會攔）：改在原頁面開。
    NewWindow(u32, String),
    McpTimer(u64, crate::service::automation::waits::Timer),
    PageFocus(u32),
    /// WebView2 取得焦點時視窗收不到按鍵，F11 由各 WebView 轉送。
    #[cfg_attr(not(windows), allow(dead_code))]
    ToggleFullscreen,
    /// Ctrl+Tab／Ctrl+Shift+Tab：循環切換選取窗格。
    CyclePane { back: bool },
    /// Ctrl+方向鍵：移動選取窗格或分割版面。
    MovePane(Direction),
    /// Ctrl+W：關閉選取窗格的 bookmark。
    CloseCurrent,
    /// 匯出／匯入用的隱藏頁面：（序號, 載入完成的網址）。
    ProbeLoaded(u32, String),
    /// （序號, 腳本回傳值的 JSON）
    ProbeResult(u32, String),
    ProbeTimeout(u32),
    /// MCP client 的工具呼叫（只有 `--mcp` 啟動才會送）。
    Mcp(McpCall),
    /// MCP client 關閉了 stdin，程式跟著結束。
    McpClosed,
    /// 只有除錯模式會送（只編進 debug 建置）。
    #[cfg(debug_assertions)]
    Dump,
}

pub fn make_ipc_handler(source: Source, proxy: EventLoopProxy<UserEvent>) -> impl Fn(Request<String>) + 'static {
    move |request: Request<String>| {
        let body = request.body();
        match parse_command(body) {
            Ok(cmd) => {
                let _ = proxy.send_event(UserEvent::Ipc(source, cmd));
            }
            Err(e) => dlog!("[ipc] 無法解析訊息: {body} ({e})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每個指令一個樣本；新增指令時必須加進來，否則 `every_command_has_the_expected_owner` 會抓不到。
    /// `None` 表示兩個來源都能送。
    const SAMPLES: &[(&str, Option<Source>)] = &[
        (r#"{"cmd":"set_layout","count":2}"#, Some(Source::Shell)),
        (r#"{"cmd":"focus_pane","index":1}"#, Some(Source::Shell)),
        (r#"{"cmd":"open_bookmark","id":3}"#, Some(Source::Shell)),
        (r#"{"cmd":"toggle_sidebar"}"#, Some(Source::Shell)),
        (r#"{"cmd":"open_manage","tab":"bookmarks"}"#, None),
        (r#"{"cmd":"open_add_bookmark"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"open_add_profile"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"open_edit_bookmark","id":3}"#, Some(Source::Overlay)),
        (r#"{"cmd":"open_edit_profile","id":3}"#, Some(Source::Overlay)),
        (r#"{"cmd":"ask_delete_bookmark","id":3}"#, Some(Source::Overlay)),
        (r#"{"cmd":"ask_delete_profile","id":3}"#, Some(Source::Overlay)),
        (r#"{"cmd":"save_bookmark","id":null,"name":"a","url":"https://a.com","profile_id":1}"#, Some(Source::Overlay)),
        (r#"{"cmd":"add_profile","name":"x"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"rename_profile","id":1,"name":"y"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"confirm"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"close_overlay"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"export_profile","id":1}"#, Some(Source::Overlay)),
        (r#"{"cmd":"import_profile"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"cancel_transfer"}"#, Some(Source::Overlay)),
        (r#"{"cmd":"close_bookmark","id":3}"#, Some(Source::Shell)),
        (r#"{"cmd":"reorder_bookmarks","ids":[2,1]}"#, Some(Source::Shell)),
        (r#"{"cmd":"focus_address","index":1}"#, Some(Source::Shell)),
        (r#"{"cmd":"navigate_pane","index":0,"url":"a.com"}"#, Some(Source::Shell)),
        (r#"{"cmd":"ready"}"#, None),
    ];

    #[test]
    fn every_sample_parses() {
        for (json, _) in SAMPLES {
            assert!(parse_command(json).is_ok(), "{json}");
        }
    }

    #[test]
    fn every_command_has_the_expected_owner() {
        for (json, owner) in SAMPLES {
            let cmd = parse_command(json).unwrap();
            let (shell, overlay) = (cmd.allowed_from(Source::Shell), cmd.allowed_from(Source::Overlay));
            match owner {
                Some(Source::Shell) => assert!(shell && !overlay, "{json}"),
                Some(Source::Overlay) => assert!(overlay && !shell, "{json}"),
                None => assert!(shell && overlay, "{json}"),
            }
        }
    }

    #[test]
    fn destructive_commands_cannot_come_from_shell() {
        for json in [
            r#"{"cmd":"confirm"}"#,
            r#"{"cmd":"ask_delete_profile","id":1}"#,
            r#"{"cmd":"ask_delete_bookmark","id":1}"#,
            r#"{"cmd":"save_bookmark","id":1,"name":"x","url":"https://a.com","profile_id":1}"#,
            r#"{"cmd":"rename_profile","id":1,"name":"x"}"#,
        ] {
            assert!(!parse_command(json).unwrap().allowed_from(Source::Shell), "{json}");
        }
    }

    #[test]
    fn window_commands_come_only_from_the_shell() {
        for json in [
            r#"{"cmd":"window_drag"}"#,
            r#"{"cmd":"window_resize","edge":"north_west"}"#,
            r#"{"cmd":"window_minimize"}"#,
            r#"{"cmd":"window_toggle_maximize"}"#,
            r#"{"cmd":"window_close"}"#,
        ] {
            let cmd = parse_command(json).unwrap();
            assert!(cmd.allowed_from(Source::Shell) && !cmd.allowed_from(Source::Overlay), "{json}");
            assert!(cmd.allowed_during_transfer(), "{json}");
        }
    }

    #[test]
    fn only_layout_and_cancel_commands_run_during_a_transfer() {
        for json in [
            r#"{"cmd":"ready"}"#,
            r#"{"cmd":"toggle_sidebar"}"#,
            r#"{"cmd":"set_layout","count":2}"#,
            r#"{"cmd":"focus_pane","index":0}"#,
            r#"{"cmd":"cancel_transfer"}"#,
            r#"{"cmd":"close_overlay"}"#,
        ] {
            assert!(parse_command(json).unwrap().allowed_during_transfer(), "{json}");
        }
        // 會改資料、換選取或再開一個作業的指令，作業進行中一律不處理。
        for json in [
            r#"{"cmd":"confirm"}"#,
            r#"{"cmd":"ask_delete_profile","id":1}"#,
            r#"{"cmd":"ask_delete_bookmark","id":1}"#,
            r#"{"cmd":"rename_profile","id":1,"name":"x"}"#,
            r#"{"cmd":"add_profile","name":"x"}"#,
            r#"{"cmd":"save_bookmark","id":1,"name":"x","url":"https://a.com","profile_id":1}"#,
            r#"{"cmd":"open_bookmark","id":1}"#,
            r#"{"cmd":"focus_address","index":0}"#,
            r#"{"cmd":"navigate_pane","index":0,"url":"a.com"}"#,
            r#"{"cmd":"close_bookmark","id":1}"#,
            r#"{"cmd":"reorder_bookmarks","ids":[1]}"#,
            r#"{"cmd":"open_manage","tab":"profiles"}"#,
            r#"{"cmd":"export_profile","id":1}"#,
            r#"{"cmd":"import_profile"}"#,
        ] {
            assert!(!parse_command(json).unwrap().allowed_during_transfer(), "{json}");
        }
    }

    #[test]
    fn payload_fields_are_read() {
        assert_eq!(parse_command(r#"{"cmd":"open_manage","tab":"profiles"}"#).unwrap(), Cmd::OpenManage { tab: Tab::Profiles });
        assert_eq!(
            parse_command(r#"{"cmd":"save_bookmark","id":null,"name":"a","url":"u","profile_id":null}"#).unwrap(),
            Cmd::SaveBookmark { id: None, name: "a".into(), url: "u".into(), profile_id: None, alias: None }
        );
        assert_eq!(parse_command(r#"{"cmd":"open_edit_profile","id":3}"#).unwrap(), Cmd::OpenEditProfile { id: 3 });
        assert_eq!(parse_command(r#"{"cmd":"open_add_profile"}"#).unwrap(), Cmd::OpenAddProfile);
        assert_eq!(parse_command(r#"{"cmd":"reorder_bookmarks","ids":[3,1]}"#).unwrap(), Cmd::ReorderBookmarks { ids: vec![3, 1] });
        for bad in [r#"{"cmd":"reorder_bookmarks"}"#, r#"{"cmd":"reorder_bookmarks","ids":["1"]}"#, r#"{"cmd":"reorder_bookmarks","ids":[-1]}"#] {
            assert!(parse_command(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn extra_fields_are_ignored() {
        assert_eq!(parse_command(r#"{"cmd":"confirm","evil":true}"#).unwrap(), Cmd::Confirm);
    }

    #[test]
    fn unknown_missing_or_miscased_commands_are_rejected() {
        for bad in [
            r#"{"cmd":"drop_database"}"#,
            r#"{"foo":"bar"}"#,
            r#"{"cmd":"Confirm"}"#,
            r#"{"cmd":"setLayout","count":1}"#,
            r#"{"cmd":"set_layout"}"#,
            r#"{"cmd":"set_layout","count":-1}"#,
            r#"{"cmd":"open_bookmark","id":"3"}"#,
            r#"{"cmd":"open_manage","tab":"settings"}"#,
            r#"{"cmd":"open_manage"}"#,
            r#"{"cmd":"open_bookmark_menu","id":3,"x":1,"y":2}"#,
            r#"{"cmd":"open_profiles"}"#,
            r#"{"cmd":"open_edit_profile"}"#,
            r#"{"cmd":"open_edit_profile","id":"3"}"#,
            "not json",
            "",
        ] {
            assert!(parse_command(bad).is_err(), "{bad}");
        }
    }
}
