//! Host：視窗裡所有 WebView 的擁有者，負責「建立、擺放、顯示或隱藏」。
//! 畫面上有什麼、點了會怎樣，都在 `service/workspace.rs`；這裡只照它回傳的 `Effects` 執行。
//!
//! 由下往上疊三層（gtk::Fixed 裡後加的在上面）：
//!   1. shell   —— Vue 主介面，整個視窗大，畫左側 bar、窗格網址列
//!   2. pages   —— 每個 bookmark 一個 WebView（第一次被點才建立），只佔窗格的頁面區，沒有 ipc handler。
//!                 同一個 profile 的 bookmark 共用同一個 WebContext（同一組 cookie 與登入狀態）
//!   3. overlay —— Vue 彈出層（選單、表單、確認），整個視窗大、透明，平常隱藏
use crate::api::ipc::{make_ipc_handler, Cmd, ResizeEdge, Source, UserEvent};
use crate::domain::models::{Data, Profile};
use crate::infra::debug::dlog;
use crate::infra::protocol;
use crate::service::automation::{address, waits::Waits};
use crate::service::cleanup;
use crate::service::layout::{self, Rect};
use crate::service::layout::Direction;
use crate::service::shortcut::{Arrows, Verdict};
use crate::service::store::Store;
use crate::service::transfer::ProfileFile;
use crate::service::workspace::{Effects, Workspace};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;
use tao::window::{ResizeDirection, Window};
use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "linux")]
use gtk::prelude::*;
#[cfg(target_os = "linux")]
use wry::{WebViewBuilderExtUnix, WebViewExtUnix};

/// F11 防彈跳時間。
const F11_DEBOUNCE: Duration = Duration::from_millis(300);

// 移動窗格後焦點會換到別的 WebView，放開事件由它收到，所以狀態要跨 WebView 共用。
#[cfg(windows)]
thread_local! {
    pub static ARROWS: std::cell::RefCell<Arrows> = Default::default();
}

/// Windows：焦點在 WebView2 裡時按鍵不會到 tao 視窗，要向每個 WebView 監聽快捷鍵（F11、Ctrl+Tab、Ctrl+W、Ctrl+方向鍵）。
/// 在這裡標記為已處理的按鍵，網頁內容收不到。
#[cfg(windows)]
fn watch_keys(webview: &WebView, proxy: &EventLoopProxy<UserEvent>) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_PHYSICAL_KEY_STATUS};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_DOWN, VK_LEFT, VK_LWIN, VK_MENU, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP, VK_W};
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP};
    use wry::WebViewExtWindows;
    const VK_F11: u32 = 0x7A;
    let p = proxy.clone();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        let mut key = 0;
        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
            args.PhysicalKeyStatus(&mut status)?;
            if key == VK_F11 && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                args.SetHandled(true)?;
                if !status.WasKeyDown.as_bool() {
                    let _ = p.send_event(UserEvent::ToggleFullscreen);
                }
            }
            let dir = [(VK_LEFT, Direction::Left), (VK_RIGHT, Direction::Right), (VK_UP, Direction::Up), (VK_DOWN, Direction::Down)]
                .into_iter()
                .find_map(|(vk, dir)| (key == u32::from(vk.0)).then_some(dir));
            if let Some(dir) = dir {
                let held = |vk: u16| GetKeyState(vk as i32) < 0;
                let verdict = ARROWS.with_borrow_mut(|a| {
                    if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                        a.press(dir, held(VK_CONTROL.0) && ![VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| held(k.0)))
                    } else if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP {
                        a.release(dir)
                    } else {
                        Verdict::Pass
                    }
                });
                if verdict != Verdict::Pass {
                    args.SetHandled(true)?;
                }
                if let Verdict::Move(dir) = verdict {
                    let _ = p.send_event(UserEvent::MovePane(dir));
                }
            }
            // AltGr 是 Ctrl+Alt，所以 Alt 按著時不攔。
            let held = |vk: u16| GetKeyState(vk as i32) < 0;
            if key == u32::from(VK_TAB.0) && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && held(VK_CONTROL.0) && !held(VK_MENU.0) {
                args.SetHandled(true)?;
                if !status.WasKeyDown.as_bool() {
                    let _ = p.send_event(UserEvent::CyclePane { back: held(VK_SHIFT.0) });
                }
            }
            // Ctrl+Shift+W 不是這個快捷鍵，留給網頁。
            if key == u32::from(VK_W.0) && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && held(VK_CONTROL.0) && !held(VK_MENU.0) && !held(VK_SHIFT.0) {
                args.SetHandled(true)?;
                if !status.WasKeyDown.as_bool() {
                    let _ = p.send_event(UserEvent::CloseCurrent);
                }
            }
        }
        Ok(())
    }));
    let mut token = 0;
    if let Err(e) = unsafe { webview.controller().add_AcceleratorKeyPressed(&handler, &mut token) } {
        dlog!("[host] 無法監聽快捷鍵: {e}");
    }
}

/// custom protocol "app" 在各平台的網址格式不同：Windows（WebView2）是 `http://app.localhost/...`，
/// Linux（WebKitGTK）是 `app://localhost/...`。用錯格式時 webview 不會報錯，只會顯示空白畫面。
#[cfg(windows)]
const APP_URL: &str = "http://app.localhost/index.html";
#[cfg(not(windows))]
const APP_URL: &str = "app://localhost/index.html";

fn wry_rect(r: Rect) -> wry::Rect {
    wry::Rect {
        position: wry::dpi::LogicalPosition::new(r.x, r.y).into(),
        size: wry::dpi::LogicalSize::new(r.w, r.h).into(),
    }
}

/// WebView 的容器。Linux 用 gtk::Fixed（可各自指定位置與大小，後加的疊在上面）；
/// 其他平台直接掛在視窗上（build_as_child）。
struct Container {
    window: Window,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
    /// Linux：包住 fixed 的外層。fixed 放在 gtk::Overlay 的浮層，子 WebView 的尺寸需求
    /// 才不會變成視窗的最小尺寸（否則視窗只能放大、最大化後縮不回去）。
    #[cfg(target_os = "linux")]
    frame: gtk::Overlay,
    /// Linux：frame 四周目前留的邊距。子 WebView 蓋住的地方，GTK 視窗收不到滑鼠事件，
    /// 留一圈讓 tao 的無邊框縮放（游標與拖曳）有作用。
    #[cfg(target_os = "linux")]
    edge: std::cell::Cell<i32>,
}

/// Linux 縮放邊距（邏輯像素），不大於 tao 判定邊緣的 5px。
#[cfg(target_os = "linux")]
const EDGE: i32 = 4;

impl Container {
    fn new(window: Window) -> Container {
        #[cfg(target_os = "linux")]
        {
            use tao::platform::unix::WindowExtUnix;
            let vbox = window.default_vbox().expect("無法取得視窗的 GTK 容器");
            let fixed = gtk::Fixed::new();
            let frame = gtk::Overlay::new();
            frame.add(&gtk::Box::new(gtk::Orientation::Vertical, 0));
            frame.add_overlay(&fixed);
            vbox.pack_start(&frame, true, true, 0);
            frame.show_all();
            // 邊距露出的是視窗本身的底色，改成跟標題列一樣。
            let css = gtk::CssProvider::new();
            if css.load_from_data(b"window { background-color: #181818; }").is_ok() {
                window.gtk_window().style_context().add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
            let c = Container { window, fixed, frame, edge: std::cell::Cell::new(0) };
            c.set_edge(true);
            c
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

    /// 開關 Linux 的縮放邊距；其他平台不做事。
    fn set_edge(&self, on: bool) {
        #[cfg(target_os = "linux")]
        {
            let m = if on { EDGE } else { 0 };
            self.edge.set(m);
            self.frame.set_margin_start(m);
            self.frame.set_margin_end(m);
            self.frame.set_margin_top(m);
            self.frame.set_margin_bottom(m);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = on;
        }
    }

    /// WebView 可用的區域大小。
    fn logical_size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        #[cfg(target_os = "linux")]
        let edge = f64::from(self.edge.get()) * 2.0;
        #[cfg(not(target_os = "linux"))]
        let edge = 0.0;
        ((s.width - edge).max(0.0), (s.height - edge).max(0.0))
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
            // 隱藏中的 widget 呼叫 set_size_request，GTK 不會清掉舊的尺寸快取，顯示後仍用舊大小
            // （實測：舊高度 652 把 Fixed 撐到 1014，視窗跟著長大）。所以擺放後一定要讓它重新計算。
            w.queue_resize();
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = wv.set_bounds(wry_rect(r));
        }
    }

    /// 把 WebView 提到最上層。新建的 WebView 會蓋在先前的之上，彈出層要靠這個拉回來。
    fn raise(&self, wv: &WebView) {
        #[cfg(target_os = "linux")]
        {
            let w = wv.webview();
            self.fixed.remove(&w);
            self.fixed.put(&w, 0, 0);
        }
        // 每個子 WebView 有自己的容器視窗，調整它在同層視窗間的順序。
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
            use wry::WebViewExtWindows;
            let mut hwnd = HWND::default();
            let raised = unsafe {
                wv.controller()
                    .ParentWindow(&mut hwnd)
                    .and_then(|_| SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE))
            };
            if let Err(e) = raised {
                dlog!("[host] 無法把 webview 提到最上層: {e}");
            }
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = wv;
        }
    }
}

/// 一個 bookmark 的頁面。它用哪個 profile 的瀏覽資料，建立時就決定了，之後不能換（要換就得重建）。
struct Page {
    webview: WebView,
}

/// 每個 profile 一份 WebContext（獨立的 cookie、localStorage、快取）；
/// 同一個 profile 的所有頁面共用它。頁面沒有 ipc handler。
fn make_page(c: &Container, proxy: &EventLoopProxy<UserEvent>, ctx: &mut WebContext, id: u32, url: &str, rect: Rect, visible: bool, mcp: bool) -> Page {
    let p = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(ctx)
        .with_bounds(wry_rect(rect))
        .with_visible(visible)
        .with_url(url)
        .with_on_page_load_handler(move |ev, u| {
            let _ = p.send_event(match ev {
                PageLoadEvent::Started => UserEvent::PageCommitted(id),
                PageLoadEvent::Finished => UserEvent::PageUrl(id, u),
            });
        })
        // 只用來得知「導覽開始了」，一律放行。
        .with_navigation_handler({
            let p = proxy.clone();
            move |_| {
                let _ = p.send_event(UserEvent::PageNavigating(id));
                true
            }
        });
    // MCP 模式：AI 看不到第二個視窗，開新分頁的要求改在原頁面開。一般模式維持原本行為。
    let builder = if mcp {
        let p = proxy.clone();
        builder.with_new_window_req_handler(move |url, _| {
            let _ = p.send_event(UserEvent::NewWindow(id, url));
            wry::NewWindowResponse::Deny
        })
    } else {
        builder
    };
    let webview = c.build(builder);
    #[cfg(windows)]
    watch_keys(&webview, proxy);

    // 使用者點進頁面時，頁面 WebView 取得焦點：由 Rust 這邊偵測，讓該窗格變成「選取中」。
    #[cfg(target_os = "linux")]
    {
        let p = proxy.clone();
        webview.webview().connect_focus_in_event(move |_, _| {
            let _ = p.send_event(UserEvent::PageFocus(id));
            gtk::glib::Propagation::Proceed
        });
    }
    #[cfg(windows)]
    {
        use webview2_com::FocusChangedEventHandler;
        use wry::WebViewExtWindows;
        let p = proxy.clone();
        let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
            let _ = p.send_event(UserEvent::PageFocus(id));
            Ok(())
        }));
        let mut token = 0;
        // 註冊失敗只影響「點頁面就選取窗格」，不中斷程式。
        if let Err(e) = unsafe { webview.controller().add_GotFocus(&handler, &mut token) } {
            dlog!("[host] 無法監聽頁面焦點: {e}");
        }
    }
    Page { webview }
}

/// Linux：按鍵先到 GTK 主視窗，再轉給有焦點的 WebView。在視窗這層攔 Ctrl+Tab、Ctrl+W、Ctrl+方向鍵並停止傳遞，
/// 一處就涵蓋 shell、overlay 與所有頁面，網頁內容收不到（GTK 內建的 Ctrl+Tab 移焦點也一併擋掉）。
#[cfg(target_os = "linux")]
fn watch_shortcut_keys(window: &Window, proxy: &EventLoopProxy<UserEvent>) {
    use gtk::gdk::{keys::constants as key, ModifierType};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    use tao::platform::unix::WindowExtUnix;

    let is_tab = |e: &gtk::gdk::EventKey| e.keyval() == key::Tab || e.keyval() == key::ISO_Left_Tab;
    // Caps Lock 開著時 keyval 是大寫 W。
    let is_w = |e: &gtk::gdk::EventKey| e.keyval() == key::w || e.keyval() == key::W;
    let direction = |e: &gtk::gdk::EventKey| match e.keyval() {
        k if k == key::Left => Some(Direction::Left),
        k if k == key::Right => Some(Direction::Right),
        k if k == key::Up => Some(Direction::Up),
        k if k == key::Down => Some(Direction::Down),
        _ => None,
    };
    let arrows = Rc::new(RefCell::new(Arrows::default()));
    let arrows_pressed = arrows.clone();
    // 按住不放的重複按鍵不算。
    let down = Rc::new((Cell::new(false), Cell::new(false)));
    let p = proxy.clone();
    let pressed = down.clone();
    window.gtk_window().connect_key_press_event(move |_, e| {
        let state = e.state();
        if let Some(dir) = direction(e) {
            // 只攔單純的 Ctrl+方向鍵；加了 Alt、Shift、Win(Super) 的組合留給系統或網頁。
            let others = ModifierType::MOD1_MASK | ModifierType::SHIFT_MASK | ModifierType::SUPER_MASK | ModifierType::MOD4_MASK;
            let ctrl_only = state.contains(ModifierType::CONTROL_MASK) && !state.intersects(others);
            let verdict = arrows_pressed.borrow_mut().press(dir, ctrl_only);
            if let Verdict::Move(dir) = verdict {
                let _ = p.send_event(UserEvent::MovePane(dir));
            }
            if verdict != Verdict::Pass {
                return gtk::glib::Propagation::Stop;
            }
        }
        if !state.contains(ModifierType::CONTROL_MASK) || state.contains(ModifierType::MOD1_MASK) {
            return gtk::glib::Propagation::Proceed;
        }
        let shift = state.contains(ModifierType::SHIFT_MASK);
        let (held, event) = if is_tab(e) {
            (&pressed.0, UserEvent::CyclePane { back: shift })
        } else if is_w(e) && !shift {
            (&pressed.1, UserEvent::CloseCurrent)
        } else {
            return gtk::glib::Propagation::Proceed;
        };
        if !held.replace(true) {
            let _ = p.send_event(event);
        }
        gtk::glib::Propagation::Stop
    });
    window.gtk_window().connect_key_release_event(move |_, e| {
        if let Some(dir) = direction(e) {
            if arrows.borrow_mut().release(dir) != Verdict::Pass {
                return gtk::glib::Propagation::Stop;
            }
        }
        if is_tab(e) {
            down.0.set(false);
        }
        if is_w(e) {
            down.1.set(false);
        }
        gtk::glib::Propagation::Proceed
    });
}

#[path = "host_mcp.rs"]
mod host_mcp;
#[path = "host_transfer.rs"]
mod host_transfer;
use host_transfer::Job;

/// 取得（或建立）profile 的瀏覽資料。資料夾位置由 profile 自己的 `data_dir`（UUID）決定，跟 id、名稱無關。
fn profile_context<'a>(contexts: &'a mut HashMap<u32, Box<WebContext>>, webviews_dir: &std::path::Path, profile: &Profile) -> &'a mut WebContext {
    contexts.entry(profile.id).or_insert_with(|| {
        let dir = profile.data_path(webviews_dir);
        std::fs::create_dir_all(&dir).expect("無法建立 profile 資料夾");
        Box::new(WebContext::new(Some(dir)))
    })
}

pub struct Host {
    c: Container,
    proxy: EventLoopProxy<UserEvent>,
    /// 各 profile 瀏覽資料夾所在的資料夾（`WEB_SANDBOX_WEBVIEWS_DIR`）。
    webviews_dir: PathBuf,
    ws: Workspace,
    shell: WebView,
    overlay: WebView,
    /// 以 bookmark id 為鍵。欄位順序有意義：WebView 要先於它用的 WebContext 釋放，所以 pages 必須宣告在 contexts 前面。
    pages: HashMap<u32, Page>,
    /// 進行中的匯出／匯入。它持有隱藏的 WebView，所以要宣告在 contexts 前面。
    job: Option<Job>,
    /// 以 profile id 為鍵，第一次有頁面用到時才建立。
    contexts: HashMap<u32, Box<WebContext>>,
    /// 等頁面結果的 MCP 工具呼叫。
    waits: Waits,
    /// 是否由 MCP client 啟動（`--mcp`）。
    mcp: bool,
    /// 進入全螢幕前的一般視窗大小（離開全螢幕時要先縮回這個大小，原因見 toggle_fullscreen）。
    normal_size: (f64, f64),
    last_f11: Option<Instant>,
}

impl Host {
    pub fn new(window: Window, proxy: EventLoopProxy<UserEvent>, db_path: PathBuf, webviews_dir: PathBuf, seed: Data, mcp: bool) -> Host {
        let c = Container::new(window);
        let size = c.logical_size();
        let ws = Workspace::new(Store::load(db_path, seed), size);
        let full = layout::full(size.0, size.1);
        cleanup::sweep(&webviews_dir, |dir| ws.store.data.profiles.iter().any(|p| p.data_dir == dir));

        // 第 1 層：shell
        let shell = c.build(
            WebViewBuilder::new()
                .with_bounds(wry_rect(full))
                .with_url(APP_URL)
                .with_custom_protocol("app".to_string(), protocol::shell_protocol_handler)
                .with_ipc_handler(make_ipc_handler(Source::Shell, proxy.clone())),
        );

        // 第 2 層：頁面。啟動時一個都不建，bookmark 第一次被點才建立（見 add_page）。

        // 第 3 層：overlay（透明、平常隱藏）。一定要最後建，才會疊在 pages 之上。
        let overlay = c.build(
            WebViewBuilder::new()
                .with_transparent(true)
                .with_visible(false)
                .with_bounds(wry_rect(full))
                .with_url(format!("{APP_URL}#/overlay"))
                .with_custom_protocol("app".to_string(), protocol::shell_protocol_handler)
                .with_ipc_handler(make_ipc_handler(Source::Overlay, proxy.clone())),
        );

        #[cfg(windows)]
        for wv in [&shell, &overlay] {
            watch_keys(wv, &proxy);
        }

        #[cfg(target_os = "linux")]
        watch_shortcut_keys(&c.window, &proxy);

        let host = Host { c, proxy, webviews_dir, ws, shell, overlay, pages: HashMap::new(), job: None, contexts: HashMap::new(), waits: Waits::default(), mcp, normal_size: size, last_f11: None };
        host.relayout_views();
        host.push_state();
        host
    }

    // ---------- 視窗 ----------

    pub fn on_resize(&mut self) {
        let maximized = self.c.window.is_maximized();
        self.ws.set_maximized(maximized);
        // 最大化、全螢幕時不需要縮放邊距。
        self.c.set_edge(!maximized && self.c.window.fullscreen().is_none());
        // 全螢幕旗標一律以視窗實際狀態為準（視窗管理員可能自行進出全螢幕）。
        self.ws.set_fullscreen(self.c.window.fullscreen().is_some());
        let s = self.c.logical_size();
        // 不以「尺寸有沒有變」決定要不要重排：Windows 最大化／全螢幕時，
        // Resized 可能在 inner_size 還沒更新、或 DPI 剛變時先到，之後不再有事件，
        // shell 就停在舊高度，底部露出黑帶。每次 resize 都用當下尺寸重排。
        if s != self.ws.size() {
            dlog!("[host] on_resize {:?} -> {:?}", self.ws.size(), s);
        }
        self.ws.set_size(s);
        self.relayout_views();
        self.push_state();
    }

    /// F11：切換視窗全螢幕。是否全螢幕直接問視窗，不自己記旗標（視窗管理員可能自行退出全螢幕）。
    ///
    /// 離開時要「先」把版面縮回一般大小，再取消全螢幕：每個 webview 的 set_size_request 會變成
    /// 視窗的最小尺寸，如果還維持全螢幕大小的需求，視窗會被卡在全螢幕的大小縮不回去。
    pub fn toggle_fullscreen(&mut self) {
        use tao::window::Fullscreen;
        // 防彈跳：實測按一次會收到「按下、放開、再按下」，不防的話會「進入又立刻離開」。
        if self.last_f11.is_some_and(|t| t.elapsed() < F11_DEBOUNCE) {
            return;
        }
        self.last_f11 = Some(Instant::now());
        if self.c.window.fullscreen().is_none() {
            self.normal_size = self.ws.size();
            dlog!("[host] 進入全螢幕（一般大小 {:?}）", self.normal_size);
            self.c.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
            self.ws.set_fullscreen(true);
            // 先用視窗當下尺寸重排，不要等 Resized 事件才補（見 on_resize 說明）。
            self.ws.set_size(self.c.logical_size());
            self.relayout_views();
            self.push_state();
        } else {
            dlog!("[host] 離開全螢幕，先縮回 {:?}", self.normal_size);
            self.ws.set_fullscreen(false);
            self.ws.set_size(self.normal_size);
            self.relayout_views();
            self.push_state();
            self.c.window.set_fullscreen(None);
        }
    }

    // ---------- 擺放與推送 ----------

    /// 彈出層不蓋住標題列，面板開著時仍可拖曳、最小化、關閉視窗。
    fn overlay_rect(&self) -> Rect {
        let (w, h) = self.ws.size();
        let top = self.ws.title_h();
        Rect { x: 0.0, y: top, w, h: (h - top).max(0.0) }
    }

    /// 把彈出層提到最上層。Linux 的 raise 會把位置歸零，所以要重新擺放。
    fn raise_overlay(&self) {
        self.c.raise(&self.overlay);
        self.c.place(&self.overlay, self.overlay_rect());
    }

    fn relayout_views(&self) {
        let (w, h) = self.ws.size();
        let full = layout::full(w, h);
        self.c.place(&self.shell, full);
        self.c.place(&self.overlay, self.overlay_rect());
        for (id, rect) in self.ws.placements() {
            let Some(page) = self.pages.get(&id) else { continue };
            match rect {
                Some(r) => {
                    // 先顯示再擺放：搭配 place() 裡的 queue_resize，確保用的是新尺寸。
                    let _ = page.webview.set_visible(true);
                    self.c.place(&page.webview, r);
                }
                None => {
                    let _ = page.webview.set_visible(false);
                }
            }
        }
    }

    fn push_state(&self) {
        let payload = serde_json::json!({ "type": "state", "data": self.ws.snapshot() });
        // 雙重 to_string：確保能安全嵌進 JS 程式碼（引號、反斜線、換行、unicode）。
        let Ok(json_str) = serde_json::to_string(&payload) else { return };
        let Ok(literal) = serde_json::to_string(&json_str) else { return };
        let script = format!("window.__bridgeReceive({literal})");
        for wv in [&self.shell, &self.overlay] {
            if let Err(e) = wv.evaluate_script(&script) {
                dlog!("[host] evaluate_script 失敗: {e}");
            }
        }
    }

    fn focus_selected_page(&self) {
        if let Some(page) = self.ws.focused_bookmark().and_then(|id| self.pages.get(&id)) {
            let _ = page.webview.focus();
        }
    }

    /// 建立 bookmark 的頁面：載入 bookmark 的網址，用它所屬 profile 的瀏覽資料（沒有就先建立）。
    fn add_page(&mut self, id: u32) {
        let Some(b) = self.ws.store.bookmark(id).cloned() else { return };
        let (w, h) = self.ws.size();
        let fallback = layout::page_rect(layout::pane_rects(w, h, self.ws.count())[0]);
        let Some(profile) = self.ws.store.profile(b.profile_id).cloned() else { return };
        let ctx = profile_context(&mut self.contexts, &self.webviews_dir, &profile);
        let page = make_page(&self.c, &self.proxy, ctx, id, &b.url, fallback, false, self.mcp);
        self.pages.insert(id, page);
        // 新 webview 會疊在 overlay 之上，要把 overlay 拉回最上層。
        self.raise_overlay();
    }

    fn apply(&mut self, fx: Effects) {
        // 順序：先關頁面，再釋放 profile 的瀏覽資料（WebView 要先於 WebContext 釋放），最後才建立新頁面。
        for id in &fx.remove_pages {
            self.pages.remove(id);
            self.waits.removed(*id);
        }
        if let Some((pid, data_dir)) = &fx.remove_profile {
            self.contexts.remove(pid);
            cleanup::delete_profile_dir(&self.webviews_dir, data_dir);
        }
        if let Some(id) = fx.add_page {
            self.add_page(id);
        }
        if let Some((id, url)) = &fx.load {
            if let Some(page) = self.pages.get(id) {
                let _ = page.webview.load_url(url);
            }
        }
        if fx.relayout {
            self.relayout_views();
        }
        match fx.overlay_visible {
            Some(true) => {
                self.raise_overlay();
                let _ = self.overlay.set_visible(true);
                let _ = self.overlay.focus();
            }
            Some(false) => {
                let _ = self.overlay.set_visible(false);
            }
            None => {}
        }
        if fx.focus_page {
            self.focus_selected_page();
        }
        if fx.focus_shell {
            let _ = self.shell.focus();
        }
        self.push_state();
    }

    // ---------- 事件 ----------

    pub fn on_user_event(&mut self, ev: UserEvent) {
        match ev {
            UserEvent::Ipc(src, cmd) => {
                dlog!("[host] {src:?} -> {cmd:?}");
                if !cmd.allowed_from(src) {
                    dlog!("[host] 拒絕：{src:?} 不能送這個指令");
                    return;
                }
                // 匯出／匯入進行中只處理版面操作與取消，其他一律忽略（例如中途刪掉正在匯出的 profile）。
                // 取消與關閉面板（Esc、點背景）都會中止作業，否則使用者只能乾等每個網站逾時。
                if self.job.is_some() {
                    if !cmd.allowed_during_transfer() {
                        dlog!("[host] 匯出／匯入進行中，忽略 {cmd:?}");
                        return;
                    }
                    match cmd {
                        Cmd::CancelTransfer => return self.cancel_transfer(),
                        Cmd::CloseOverlay => self.cancel_transfer(),
                        _ => {}
                    }
                }
                if self.on_window_cmd(&cmd) {
                    return;
                }
                match cmd {
                    Cmd::ExportProfile { id } => return self.start_export(id),
                    Cmd::ImportProfile => return self.start_import(),
                    _ => {}
                }
                let fx = self.dispatch(cmd);
                self.apply(fx);
            }
            UserEvent::PageUrl(id, url) => {
                self.ws.set_url(id, url.clone());
                self.push_state();
                let cmds = self.waits.finished(id, &url);
                self.run_commands(cmds);
            }
            UserEvent::PageNavigating(id) => self.waits.navigating(id),
            UserEvent::PageCommitted(id) => self.waits.committed(id),
            UserEvent::McpScript(token, raw) => self.on_mcp_script(token, &raw),
            UserEvent::McpTimer(token, timer) => self.on_mcp_timer(token, timer),
            UserEvent::McpImage(token, image) => self.waits.captured(token, image),
            UserEvent::NewWindow(id, url) => {
                if let (Ok(url), Some(page)) = (address::normalize(&url), self.pages.get(&id)) {
                    let _ = page.webview.load_url(&url);
                }
            }
            UserEvent::ToggleFullscreen => self.toggle_fullscreen(),
            UserEvent::CyclePane { back } => {
                let fx = self.ws.cycle_pane(back);
                if fx.focus_page {
                    self.apply(fx);
                    // 空窗格沒有頁面可接焦點；交給 shell，免得打字還進到原本的頁面。
                    if self.ws.focused_bookmark().is_none() {
                        let _ = self.shell.focus();
                    }
                }
            }
            UserEvent::MovePane(dir) => {
                let fx = self.ws.move_pane(dir);
                if fx.relayout {
                    self.apply(fx);
                    // 同 CyclePane：移到的是空窗格時，焦點交給 shell。
                    if self.ws.focused_bookmark().is_none() {
                        let _ = self.shell.focus();
                    }
                }
            }
            UserEvent::CloseCurrent => {
                if let Some(id) = self.ws.bookmark_to_close() {
                    // 走跟右鍵關閉同一個指令。
                    self.on_user_event(UserEvent::Ipc(Source::Shell, Cmd::CloseBookmark { id }));
                    // 有焦點的頁面可能剛被關掉；交給 shell。
                    let _ = self.shell.focus();
                }
            }
            UserEvent::PageFocus(id) => {
                if self.ws.focus_bookmark(id) {
                    dlog!("[host] 頁面取得焦點 -> bookmark {id}");
                    self.push_state();
                }
            }
            UserEvent::ProbeLoaded(seq, url) => self.probe_loaded(seq, &url),
            UserEvent::ProbeResult(seq, json) => self.probe_result(seq, &json),
            UserEvent::ProbeTimeout(seq) => self.probe_timeout(seq),
            UserEvent::Mcp(call) => self.on_mcp(call),
            // 結束由 main 的事件迴圈處理，Host 不需要做事。
            UserEvent::McpClosed | UserEvent::CloseWindow => {}
            #[cfg(debug_assertions)]
            UserEvent::Dump => self.dump(),
        }
    }

    /// 標題列的視窗操作；不是視窗指令時回傳 false。
    fn on_window_cmd(&self, cmd: &Cmd) -> bool {
        let window = &self.c.window;
        match cmd {
            Cmd::WindowDrag => {
                let _ = window.drag_window();
            }
            Cmd::WindowResize { edge } => {
                let _ = window.drag_resize_window(match edge {
                    ResizeEdge::North => ResizeDirection::North,
                    ResizeEdge::NorthWest => ResizeDirection::NorthWest,
                    ResizeEdge::NorthEast => ResizeDirection::NorthEast,
                });
            }
            Cmd::WindowMinimize => window.set_minimized(true),
            Cmd::WindowToggleMaximize => window.set_maximized(!window.is_maximized()),
            Cmd::WindowClose => {
                let _ = self.proxy.send_event(UserEvent::CloseWindow);
            }
            _ => return false,
        }
        true
    }

    fn dispatch(&mut self, cmd: Cmd) -> Effects {
        let ws = &mut self.ws;
        match cmd {
            Cmd::Ready => Effects::default(),
            Cmd::SetLayout { count } => ws.set_layout(count),
            Cmd::FocusPane { index } => ws.focus_pane(index),
            Cmd::OpenBookmark { id } => ws.open_bookmark(id),
            Cmd::CloseBookmark { id } => ws.close_bookmark(id),
            Cmd::ReorderBookmarks { ids } => ws.reorder_bookmarks(&ids),
            Cmd::ToggleSidebar => ws.toggle_sidebar(),
            Cmd::FocusAddress { index } => ws.focus_address(index),
            Cmd::NavigatePane { index, url } => ws.navigate_pane(index, &url),
            Cmd::OpenManage { tab } => ws.open_manage(tab),
            Cmd::OpenAddBookmark => ws.open_add_bookmark(),
            Cmd::OpenAddProfile => ws.open_add_profile(),
            Cmd::OpenEditBookmark { id } => ws.open_edit_bookmark(id),
            Cmd::OpenEditProfile { id } => ws.open_edit_profile(id),
            Cmd::AskDeleteBookmark { id } => ws.ask_delete_bookmark(id),
            Cmd::AskDeleteProfile { id } => ws.ask_delete_profile(id),
            Cmd::SaveBookmark { id, name, url, profile_id, alias } => ws.save_bookmark(id, name, url, profile_id, alias),
            Cmd::AddProfile { name } => ws.add_profile(&name),
            Cmd::RenameProfile { id, name } => ws.rename_profile(id, &name),
            Cmd::Confirm => ws.confirm(),
            Cmd::CloseOverlay => ws.close_overlay(),
            // 匯出／匯入在 on_user_event 就處理掉了（要操作 WebView 與檔案）；沒有作業時的取消不用做事。
            Cmd::ExportProfile { .. } | Cmd::ImportProfile | Cmd::CancelTransfer => Effects::default(),
            // 視窗指令由 on_window_cmd 處理。
            Cmd::WindowDrag | Cmd::WindowResize { .. } | Cmd::WindowMinimize | Cmd::WindowToggleMaximize | Cmd::WindowClose => Effects::default(),
        }
    }

    // ---------- 除錯：印出各 webview 實際看到的內容（只有 debug 建置的除錯模式會被觸發） ----------

    #[cfg(debug_assertions)]
    fn dump(&self) {
        let (w, h) = self.ws.size();
        eprintln!("[dump] count={} focus={} size=({w},{h}) pages={} contexts={} overlay={:?}", self.ws.count(), self.ws.focus(), self.pages.len(), self.contexts.len(), self.ws.overlay());
        let probe = "JSON.stringify({href:location.href,w:innerWidth,h:innerHeight,backdrop:!!document.querySelector('.backdrop'),dialog:!!document.querySelector('.dialog,.menu'),text:document.body.innerText.slice(0,80)})";
        let _ = self.shell.evaluate_script_with_callback(probe, |r| eprintln!("[dump] shell => {r}"));
        let _ = self.overlay.evaluate_script_with_callback(probe, |r| eprintln!("[dump] overlay => {r}"));
        for (id, page) in &self.pages {
            let name = self.ws.store.bookmark(*id).map(|b| b.name.clone()).unwrap_or_default();
            let id = *id;
            #[cfg(target_os = "linux")]
            {
                let widget = page.webview.webview();
                let a = widget.allocation();
                eprintln!(
                    "[dump] bookmark {id} ({name}) gtk: visible={} mapped={} alloc=({},{} {}x{}) pane_idx={:?}",
                    widget.is_visible(),
                    widget.is_mapped(),
                    a.x(),
                    a.y(),
                    a.width(),
                    a.height(),
                    self.ws.pane_of(id)
                );
            }
            let _ = page.webview.evaluate_script_with_callback(
                "document.body ? document.body.innerText : 'no body'",
                move |r| eprintln!("[dump] bookmark {id} ({name}) => {}", r.replace('\n', " | ")),
            );
        }
    }
}
