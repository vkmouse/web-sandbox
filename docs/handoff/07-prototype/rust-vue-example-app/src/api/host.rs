//! Host：視窗裡所有 WebView 的擁有者。
//!
//! 由下往上疊三層（gtk::Fixed 裡後加的在上面）：
//!   1. shell   —— Vue 主介面，整個視窗大，畫左側 bar、窗格網址列、狀態列
//!   2. pages   —— 每個 profile 一個獨立 WebView（各自的 WebContext 資料夾），只佔窗格的頁面區
//!   3. overlay —— Vue 彈出層（選單、表單、確認），整個視窗大、透明，平常隱藏
use crate::api::ipc::{make_ipc_handler, Cmd, Source, UserEvent};
use crate::infra::{fixture, protocol};
use crate::service::layout::{self, Rect};
use crate::service::store::Store;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "linux")]
use gtk::prelude::*;
#[cfg(target_os = "linux")]
use wry::{WebViewBuilderExtUnix, WebViewExtUnix};

#[cfg(windows)]
const APP_URL: &str = "http://app.localhost/index.html";
#[cfg(not(windows))]
const APP_URL: &str = "app://localhost/index.html";

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Overlay {
    BookmarkForm { id: Option<u32>, name: String, url: String, profile_id: Option<u32>, error: Option<String> },
    Menu { bookmark_id: u32, x: f64, y: f64 },
    Confirm { title: String, message: String, pending: Pending },
    Profiles { error: Option<String> },
}

#[derive(Clone, Serialize)]
#[serde(tag = "what", rename_all = "snake_case")]
enum Pending {
    DeleteBookmark { id: u32 },
    DeleteProfile { id: u32 },
}

#[derive(Serialize)]
struct PaneInfo {
    index: usize,
    profile_id: Option<u32>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    url: String,
}

/// WebView 的容器。Linux 用 gtk::Fixed（可各自指定位置與大小，後加的疊在上面）；
/// 其他平台直接掛在視窗上（build_as_child）。
struct Container {
    window: Window,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
}

impl Container {
    fn new(window: Window) -> Container {
        #[cfg(target_os = "linux")]
        {
            use tao::platform::unix::WindowExtUnix;
            let vbox = window.default_vbox().expect("無法取得視窗的 GTK 容器");
            let fixed = gtk::Fixed::new();
            vbox.pack_start(&fixed, true, true, 0);
            fixed.show_all();
            Container { window, fixed }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Container { window }
        }
    }

    fn build(&self, builder: WebViewBuilder<'_>) -> WebView {
        #[cfg(target_os = "linux")]
        {
            builder.build_gtk(&self.fixed).expect("無法建立 webview")
        }
        #[cfg(not(target_os = "linux"))]
        {
            builder.build_as_child(&self.window).expect("無法建立 webview")
        }
    }

    fn logical_size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        (s.width, s.height)
    }

    /// 擺放一個 WebView。
    /// Linux 不能用 wry 的 set_bounds：它在 gtk::Fixed 裡只做 size_allocate，沒更新 Fixed 記住的
    /// 子元件位置，所以「隱藏中換位置再顯示」或視窗縮放後，頁面會跳回舊位置。
    /// 這裡改用 GTK 標準做法：fixed.move_ 記住位置 + set_size_request 記住大小。
    fn place(&self, wv: &WebView, r: Rect) {
        #[cfg(target_os = "linux")]
        {
            let w = wv.webview();
            self.fixed.move_(&w, r.x.round() as i32, r.y.round() as i32);
            w.set_size_request(r.w.round() as i32, r.h.round() as i32);
            // 隱藏中的 widget 呼叫 set_size_request，GTK 不會清掉舊的尺寸快取，
            // 顯示後仍用舊大小（實測：舊高度 652 把 Fixed 撐到 1014，視窗跟著長大）。
            // 所以擺放後一定要讓它重新計算。
            w.queue_resize();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = wv.set_bounds(wry_rect(r));
        }
    }
}

/// 一個 profile 的頁面。欄位順序有意義：WebView 要先於 WebContext 釋放。
struct Page {
    webview: WebView,
    _ctx: Box<WebContext>,
}

fn wry_rect(r: Rect) -> wry::Rect {
    wry::Rect {
        position: wry::dpi::LogicalPosition::new(r.x, r.y).into(),
        size: wry::dpi::LogicalSize::new(r.w, r.h).into(),
    }
}

/// 每個 profile 一個 WebContext（獨立的 cookie、localStorage、快取），沒有 ipc handler。
fn make_page(
    c: &Container,
    proxy: &EventLoopProxy<UserEvent>,
    data_root: &PathBuf,
    id: u32,
    name: &str,
    rect: Rect,
    visible: bool,
) -> Page {
    let dir = data_root.join(format!("profile-{id}"));
    std::fs::create_dir_all(&dir).expect("無法建立 profile 資料夾");
    let mut ctx = Box::new(WebContext::new(Some(dir)));
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("who", name)
        .append_pair("page", "Home")
        .finish();
    let home = format!("http://127.0.0.1:{}/?{query}", fixture::PORT);
    let p = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_bounds(wry_rect(rect))
        .with_visible(visible)
        .with_url(home)
        .with_on_page_load_handler(move |ev, u| {
            if let PageLoadEvent::Finished = ev {
                let _ = p.send_event(UserEvent::PageUrl(id, u));
            }
        });
    let webview = c.build(builder);

    // 使用者點進頁面時，頁面 WebView 取得焦點：由 Rust 這邊偵測，讓該窗格變成「選取中」。
    #[cfg(target_os = "linux")]
    {
        let p = proxy.clone();
        webview.webview().connect_focus_in_event(move |_, _| {
            let _ = p.send_event(UserEvent::PageFocus(id));
            gtk::glib::Propagation::Proceed
        });
    }
    Page { webview, _ctx: ctx }
}

pub struct Host {
    c: Container,
    proxy: EventLoopProxy<UserEvent>,
    data_root: PathBuf,
    store: Store,
    shell: WebView,
    overlay: WebView,
    pages: HashMap<u32, Page>,
    urls: HashMap<u32, String>,
    order: Vec<u32>,
    count: usize,
    focus: usize,
    overlay_state: Option<Overlay>,
    size: (f64, f64),
    /// 進入全螢幕前的一般視窗大小（離開全螢幕時要先縮回這個大小，原因見 toggle_fullscreen）。
    normal_size: (f64, f64),
}

impl Host {
    pub fn new(window: Window, proxy: EventLoopProxy<UserEvent>, data_root: PathBuf) -> Host {
        let c = Container::new(window);
        let store = Store::load(data_root.join("state.json"));
        let size = c.logical_size();
        let full = wry_rect(layout::full(size.0, size.1));
        let count = 2usize;
        let order: Vec<u32> = store.data.profiles.iter().map(|p| p.id).collect();

        // 第 1 層：shell
        let shell = c.build(
            WebViewBuilder::new()
                .with_bounds(full)
                .with_url(APP_URL)
                .with_custom_protocol("app".to_string(), protocol::shell_protocol_handler)
                .with_ipc_handler(make_ipc_handler(Source::Shell, proxy.clone())),
        );

        // 第 2 層：每個 profile 一個頁面
        let panes = layout::pane_rects(size.0, size.1, count);
        let mut pages = HashMap::new();
        for p in &store.data.profiles {
            let pos = order.iter().position(|x| *x == p.id).unwrap_or(0);
            let visible = pos < count;
            let rect = layout::page_rect(panes[pos.min(panes.len() - 1)]);
            pages.insert(p.id, make_page(&c, &proxy, &data_root, p.id, &p.name, rect, visible));
        }

        // 第 3 層：overlay（透明、平常隱藏）。一定要最後建，才會疊在 pages 之上。
        let overlay = c.build(
            WebViewBuilder::new()
                .with_transparent(true)
                .with_visible(false)
                .with_bounds(full)
                .with_url(format!("{APP_URL}#/overlay"))
                .with_custom_protocol("app".to_string(), protocol::shell_protocol_handler)
                .with_ipc_handler(make_ipc_handler(Source::Overlay, proxy.clone())),
        );

        let mut host = Host {
            c,
            proxy,
            data_root,
            store,
            shell,
            overlay,
            pages,
            urls: HashMap::new(),
            order,
            count,
            focus: 0,
            overlay_state: None,
            size,
            normal_size: size,
        };
        host.relayout();
        host
    }

    // ---------- 版面 ----------

    pub fn on_resize(&mut self) {
        let s = self.c.logical_size();
        if s != self.size {
            eprintln!("[host] on_resize {:?} -> {:?}", self.size, s);
            self.size = s;
            self.relayout();
        }
    }

    /// F11：切換視窗全螢幕。是否全螢幕直接問視窗，不自己記旗標（視窗管理員可能自行退出全螢幕）。
    ///
    /// 離開時要「先」把版面縮回一般大小，再取消全螢幕：每個 webview 的 set_size_request 會變成
    /// 視窗的最小尺寸，如果還維持全螢幕大小的需求，視窗會被卡在全螢幕的大小縮不回去。
    pub fn toggle_fullscreen(&mut self) {
        use tao::window::Fullscreen;
        if self.c.window.fullscreen().is_none() {
            self.normal_size = self.size;
            eprintln!("[host] 進入全螢幕（一般大小 {:?}）", self.normal_size);
            self.c.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            eprintln!("[host] 離開全螢幕，先縮回 {:?}", self.normal_size);
            self.size = self.normal_size;
            self.relayout();
            self.c.window.set_fullscreen(None);
        }
    }

    fn relayout(&mut self) {
        let panes = layout::pane_rects(self.size.0, self.size.1, self.count);
        let full = layout::full(self.size.0, self.size.1);
        self.c.place(&self.shell, full);
        self.c.place(&self.overlay, full);
        for (id, page) in &self.pages {
            match self.order.iter().position(|p| p == id).filter(|i| *i < self.count) {
                Some(i) => {
                    // 先顯示再擺放：搭配 place() 裡的 queue_resize，確保用的是新尺寸。
                    let _ = page.webview.set_visible(true);
                    self.c.place(&page.webview, layout::page_rect(panes[i]));
                }
                None => {
                    let _ = page.webview.set_visible(false);
                }
            }
        }
        #[cfg(target_os = "linux")]
        if std::env::var("POC_DEBUG").is_ok() {
            use gtk::prelude::{ContainerExt, WidgetExt};
            let (m, n) = self.c.fixed.preferred_size();
            eprintln!("[relayout] size={:?} count={} fixed min={}x{} nat={}x{}", self.size, self.count, m.width, m.height, n.width, n.height);
            for ch in self.c.fixed.children() {
                let (cm, cn) = ch.preferred_size();
                let (x, y): (i32, i32) = (self.c.fixed.child_x(&ch), self.c.fixed.child_y(&ch));
                eprintln!("[relayout]   child vis={} at=({x},{y}) min={}x{} nat={}x{} req={:?}", ch.is_visible(), cm.width, cm.height, cn.width, cn.height, ch.size_request());
            }
        }
        self.push_state();
    }

    fn focused_profile(&self) -> Option<u32> {
        self.order.get(self.focus).copied().filter(|_| self.focus < self.count)
    }

    // ---------- 把最新狀態推回前端 ----------

    fn snapshot(&self) -> serde_json::Value {
        let rects = layout::pane_rects(self.size.0, self.size.1, self.count);
        let panes: Vec<PaneInfo> = rects
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let pid = self.order.get(i).copied();
                PaneInfo {
                    index: i,
                    profile_id: pid,
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                    url: pid.and_then(|p| self.urls.get(&p).cloned()).unwrap_or_default(),
                }
            })
            .collect();
        serde_json::json!({
            "profiles": self.store.data.profiles,
            "bookmarks": self.store.data.bookmarks,
            "layout": {
                "count": self.count, "focus": self.focus,
                "width": self.size.0, "height": self.size.1,
                "bar_w": layout::BAR_W, "status_h": layout::STATUS_H, "url_h": layout::URL_H,
                "panes": panes,
            },
            "overlay": self.overlay_state,
        })
    }

    fn push_state(&self) {
        let payload = serde_json::json!({ "type": "state", "data": self.snapshot() });
        // 雙重 to_string：確保能安全嵌進 JS 程式碼（引號、反斜線、換行、unicode）。
        let Ok(json_str) = serde_json::to_string(&payload) else { return };
        let Ok(literal) = serde_json::to_string(&json_str) else { return };
        let script = format!("window.__bridgeReceive({literal})");
        for wv in [&self.shell, &self.overlay] {
            if let Err(e) = wv.evaluate_script(&script) {
                eprintln!("[host] evaluate_script 失敗: {e}");
            }
        }
    }

    // ---------- 彈出層 ----------

    fn show_overlay(&mut self, o: Overlay) {
        let was_hidden = self.overlay_state.is_none();
        self.overlay_state = Some(o);
        if was_hidden {
            let _ = self.overlay.set_visible(true);
            let _ = self.overlay.focus();
        }
        self.push_state();
    }

    fn hide_overlay(&mut self) {
        self.overlay_state = None;
        let _ = self.overlay.set_visible(false);
        if let Some(id) = self.focused_profile() {
            if let Some(page) = self.pages.get(&id) {
                let _ = page.webview.focus();
            }
        }
        self.push_state();
    }

    // ---------- 事件 ----------

    pub fn on_user_event(&mut self, ev: UserEvent) {
        match ev {
            UserEvent::Ipc(src, cmd) => {
                eprintln!("[host] {src:?} -> {cmd:?}");
                if !cmd.allowed_from(src) {
                    eprintln!("[host] 拒絕：{src:?} 不能送這個指令");
                    return;
                }
                self.handle_cmd(cmd);
            }
            UserEvent::PageUrl(id, url) => {
                self.urls.insert(id, url);
                self.push_state();
            }
            UserEvent::PageFocus(id) => {
                if let Some(i) = self.order.iter().position(|p| *p == id).filter(|i| *i < self.count) {
                    if self.focus != i {
                        eprintln!("[host] 頁面取得焦點 -> 窗格 {i}");
                        self.focus = i;
                        self.push_state();
                    }
                }
            }
            UserEvent::Dump => self.dump(),
        }
    }

    fn handle_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Ready => self.push_state(),
            Cmd::SetLayout { count } => {
                if [1, 2, 4].contains(&count) {
                    self.count = count;
                    self.focus = self.focus.min(count - 1);
                    self.relayout();
                }
            }
            Cmd::FocusPane { index } => {
                if index < self.count {
                    self.focus = index;
                    if let Some(id) = self.focused_profile() {
                        if let Some(page) = self.pages.get(&id) {
                            let _ = page.webview.focus();
                        }
                    }
                    self.push_state();
                }
            }
            Cmd::OpenBookmark { id } => {
                let Some(b) = self.store.bookmark(id).cloned() else { return };
                let Some(pos) = self.order.iter().position(|p| *p == b.profile_id) else { return };
                // 待確認（open-questions 第 1 題）：profile 不在畫面上時，目前先和選取的窗格交換位置。
                if pos >= self.count {
                    self.order.swap(pos, self.focus);
                }
                self.focus = self.order.iter().position(|p| *p == b.profile_id).unwrap_or(0);
                if let Some(page) = self.pages.get(&b.profile_id) {
                    let _ = page.webview.load_url(&b.url);
                }
                self.relayout();
            }
            Cmd::OpenAddBookmark => {
                let profile_id = self.focused_profile().or_else(|| self.order.first().copied());
                self.show_overlay(Overlay::BookmarkForm { id: None, name: String::new(), url: String::new(), profile_id, error: None });
            }
            Cmd::OpenBookmarkMenu { id, x, y } => self.show_overlay(Overlay::Menu { bookmark_id: id, x, y }),
            Cmd::OpenEditBookmark { id } => {
                if let Some(b) = self.store.bookmark(id).cloned() {
                    self.show_overlay(Overlay::BookmarkForm { id: Some(id), name: b.name, url: b.url, profile_id: Some(b.profile_id), error: None });
                }
            }
            Cmd::AskDeleteBookmark { id } => {
                if let Some(b) = self.store.bookmark(id) {
                    let message = format!("將刪除 bookmark「{}」", b.name);
                    self.show_overlay(Overlay::Confirm { title: "刪除 bookmark".into(), message, pending: Pending::DeleteBookmark { id } });
                }
            }
            Cmd::OpenProfiles => self.show_overlay(Overlay::Profiles { error: None }),
            Cmd::AskDeleteProfile { id } => {
                if let Some(p) = self.store.profile(id) {
                    let message = format!("將刪除 profile「{}」，並連同底下 {} 個 bookmark 一併刪除", p.name, self.store.bookmark_count(id));
                    self.show_overlay(Overlay::Confirm { title: "刪除 profile".into(), message, pending: Pending::DeleteProfile { id } });
                }
            }
            Cmd::SaveBookmark { id, name, url, profile_id } => match self.store.save_bookmark(id, &name, &url, profile_id) {
                Ok(_) => {
                    self.hide_overlay();
                }
                Err(e) => self.show_overlay(Overlay::BookmarkForm { id, name, url, profile_id, error: Some(e) }),
            },
            Cmd::AddProfile { name } => match self.store.add_profile(&name) {
                Ok(id) => {
                    let pname = self.store.profile(id).map(|p| p.name.clone()).unwrap_or_default();
                    let panes = layout::pane_rects(self.size.0, self.size.1, self.count);
                    let rect = layout::page_rect(panes[0]);
                    self.order.push(id);
                    let page = make_page(&self.c, &self.proxy, &self.data_root, id, &pname, rect, false);
                    self.pages.insert(id, page);
                    // 新 webview 會疊在 overlay 之上，要把 overlay 再提到最上面。
                    self.raise_overlay();
                    self.overlay_state = Some(Overlay::Profiles { error: None });
                    self.relayout();
                }
                Err(e) => self.show_overlay(Overlay::Profiles { error: Some(e) }),
            },
            Cmd::Confirm => match self.overlay_state.clone() {
                Some(Overlay::Confirm { pending: Pending::DeleteBookmark { id }, .. }) => {
                    let _ = self.store.delete_bookmark(id);
                    self.hide_overlay();
                }
                Some(Overlay::Confirm { pending: Pending::DeleteProfile { id }, .. }) => {
                    if self.store.delete_profile(id).is_ok() {
                        self.pages.remove(&id);
                        self.urls.remove(&id);
                        self.order.retain(|p| *p != id);
                        // 版面縮小到容得下剩餘 profile 的最小版面。
                        self.count = self.count.min(layout::fit_count(self.order.len()));
                        self.focus = self.focus.min(self.count - 1);
                    }
                    self.overlay_state = Some(Overlay::Profiles { error: None });
                    self.relayout();
                }
                _ => {}
            },
            Cmd::CloseOverlay => self.hide_overlay(),
        }
    }

    /// 把 overlay 提到最上層：從容器拿掉再放回去（gtk::Fixed 裡後加的在上面）。
    fn raise_overlay(&self) {
        #[cfg(target_os = "linux")]
        {
            let w = self.overlay.webview();
            self.c.fixed.remove(&w);
            self.c.fixed.put(&w, 0, 0);
        }
    }

    // ---------- 除錯：把每個頁面實際看到的內容印出來 ----------

    fn dump(&self) {
        eprintln!("[dump] count={} focus={} size={:?} order={:?} overlay={}", self.count, self.focus, self.size, self.order, self.overlay_state.is_some());
        let probe = "JSON.stringify({href:location.href,w:innerWidth,h:innerHeight,backdrop:!!document.querySelector('.backdrop'),dialog:!!document.querySelector('.dialog,.menu'),bodyBg:getComputedStyle(document.body).backgroundColor,text:document.body.innerText.slice(0,80)})";
        let _ = self.shell.evaluate_script_with_callback(probe, |r| eprintln!("[dump] shell => {r}"));
        let _ = self.overlay.evaluate_script_with_callback(probe, |r| eprintln!("[dump] overlay => {r}"));
        for (id, page) in &self.pages {
            let name = self.store.profile(*id).map(|p| p.name.clone()).unwrap_or_default();
            let id = *id;
            #[cfg(target_os = "linux")]
            {
                use gtk::prelude::WidgetExt;
                let w = page.webview.webview();
                let a = w.allocation();
                eprintln!(
                    "[dump] profile {id} ({name}) gtk: visible={} mapped={} alloc=({},{} {}x{}) pane_idx={:?}",
                    w.is_visible(), w.is_mapped(), a.x(), a.y(), a.width(), a.height(),
                    self.order.iter().position(|p| *p == id)
                );
            }
            let _ = page.webview.evaluate_script_with_callback(
                "document.body ? document.body.innerText : 'no body'",
                move |r| eprintln!("[dump] profile {id} ({name}) => {}", r.replace('\n', " | ")),
            );
        }
    }
}
