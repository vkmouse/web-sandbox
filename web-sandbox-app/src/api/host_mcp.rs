//! MCP 工具呼叫在主執行緒的處理（WebView 只能在這裡操作）。
//! 參數檢查在 `api/mcp/manage.rs`，等待邏輯在 `service/automation/waits.rs`，這裡只操作 WebView。
use super::Host;
use crate::api::ipc::UserEvent;
use crate::api::mcp::{manage, McpCall};
use crate::infra::native::{self, Native};
use crate::infra::page_runtime;
use crate::service::automation::waits::{Command, Timer};
use crate::service::workspace::Effects;
use std::time::Duration;

impl Host {
    pub(super) fn on_mcp(&mut self, call: McpCall) {
        match manage::dispatch(&mut self.ws, &call.tool, &call.args, self.job.is_some()) {
            manage::Step::Done(outcome, fx) => {
                if fx != Effects::default() {
                    let created = fx.add_page.is_some();
                    self.apply(fx);
                    // 使用者可能正開著設定面板；新建頁面時面板會被重新疊到最上層，把鍵盤焦點還給它。
                    if created && self.ws.overlay().is_some() {
                        let _ = self.overlay.focus();
                    }
                }
                // client 可能已經逾時離開，送不出去不是錯誤。
                let _ = call.reply.send(outcome);
            }
            manage::Step::Page { page, job, fx } => {
                if fx != Effects::default() {
                    self.apply(fx);
                }
                let url = self.page_url(page);
                let cmds = self.waits.begin(page, job, &url, call.reply);
                self.run_commands(cmds);
            }
        }
    }

    pub(super) fn on_mcp_script(&mut self, token: u64, raw: &str) {
        let url = self.waits.page_of(token).map(|p| self.page_url(p)).unwrap_or_default();
        let cmds = self.waits.script(token, page_runtime::parse(raw), &url);
        self.run_commands(cmds);
    }

    pub(super) fn on_mcp_timer(&mut self, token: u64, timer: Timer) {
        let url = self.waits.page_of(token).map(|p| self.page_url(p)).unwrap_or_default();
        let cmds = self.waits.timer(token, timer, &url);
        self.run_commands(cmds);
    }

    fn page_url(&self, id: u32) -> String {
        self.pages.get(&id).and_then(|p| p.webview.url().ok()).unwrap_or_default()
    }

    /// 頁面不存在或呼叫失敗時不用特別處理：期限到了會回錯誤。
    pub(super) fn run_commands(&mut self, cmds: Vec<Command>) {
        for cmd in cmds {
            match cmd {
                Command::RunScript { token, page, script } => {
                    let Some(p) = self.pages.get(&page) else { continue };
                    let proxy = self.proxy.clone();
                    let _ = p.webview.evaluate_script_with_callback(&script, move |raw| {
                        let _ = proxy.send_event(UserEvent::McpScript(token, raw));
                    });
                }
                Command::Load { page, url } => {
                    if let Some(p) = self.pages.get(&page) {
                        let _ = p.webview.load_url(&url);
                    }
                }
                Command::Reload { page } => {
                    if let Some(p) = self.pages.get(&page) {
                        let _ = p.webview.reload();
                    }
                }
                Command::Native { token, page, action } => {
                    let Some(p) = self.pages.get(&page) else { continue };
                    // 按鍵要送到有焦點的頁面。
                    let _ = p.webview.focus();
                    match action {
                        Native::Key(k) => native::press(&p.webview, &self.proxy, token, &k),
                        Native::Click { x, y } => native::click(&p.webview, &self.proxy, token, x, y),
                    }
                }
                Command::Capture { token, page, measure } => {
                    if let Some(p) = self.pages.get(&page) {
                        native::capture(&p.webview, &self.proxy, token, &measure);
                    }
                }
                Command::Start { token, timer, ms } => {
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(ms));
                        let _ = proxy.send_event(UserEvent::McpTimer(token, timer));
                    });
                }
            }
        }
    }
}
