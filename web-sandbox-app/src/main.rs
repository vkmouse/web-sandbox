// Windows release 版走 GUI subsystem，執行時不會跟著開出 terminal。
#![cfg_attr(windows, windows_subsystem = "windows")]

mod api;
mod domain;
mod infra;
mod service;

use api::host::Host;
use api::ipc::UserEvent;
use std::path::PathBuf;
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::keyboard::KeyCode;
use tao::window::WindowBuilder;

/// 資料庫檔與瀏覽資料夾都必須由環境變數指定，不做任何 fallback。
/// SQLite 資料庫檔（profiles、bookmarks）。
const ENV_DB_PATH: &str = "WEB_SANDBOX_DB_PATH";
/// 各 profile 瀏覽資料（cookie、localStorage 等）所在的資料夾，每個 profile 一個 UUID 子資料夾。
const ENV_WEBVIEWS_DIR: &str = "WEB_SANDBOX_WEBVIEWS_DIR";

/// 錯誤記錄檔，放在執行檔旁邊。Windows release 版沒有 console，啟動失敗或 panic 時畫面上什麼都看不到，
/// 所以另外寫進這個檔案，run.bat 在程式一啟動就結束時會把它顯示出來。
const ERROR_LOG: &str = "web-sandbox-error.log";

fn log_error(msg: &str) {
    use std::io::Write;
    eprintln!("{msg}");
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(ERROR_LOG)) {
        let _ = writeln!(f, "{msg}");
    }
}

/// 讀環境變數並轉成絕對路徑（WebView2 的資料夾一定要是絕對路徑，相對路徑會被當成別處）。
fn require_env_path(key: &str) -> PathBuf {
    match std::env::var(key) {
        Ok(val) if !val.is_empty() => {
            let path = PathBuf::from(val);
            std::path::absolute(&path).unwrap_or(path)
        }
        _ => {
            log_error(&format!("[startup] 缺少必要的環境變數 {key}，程式無法啟動。"));
            log_error(&format!("[startup] 請設定 {ENV_DB_PATH}（SQLite 資料庫檔）與 {ENV_WEBVIEWS_DIR}（各 profile 瀏覽資料的資料夾）後再重新執行。"));
            std::process::exit(1);
        }
    }
}

/// 第一次啟動（資料庫還是空的）時寫進去的資料。
/// debug 建置且設了 `WEB_SANDBOX_DEBUG`：啟動測試頁面伺服器與除錯通道，初始資料改用測試頁面。
/// release 建置沒有這一段：`infra::fixture`（含沒有驗證的 `/__cmd` 通道）根本不會編進執行檔。
#[cfg(debug_assertions)]
fn initial_seed(proxy: &tao::event_loop::EventLoopProxy<UserEvent>) -> domain::models::Data {
    if !infra::debug::enabled() {
        return service::store::default_data();
    }
    infra::fixture::start(proxy.clone());
    let p = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(6));
        let _ = p.send_event(UserEvent::Dump);
    });
    infra::fixture::seed_data()
}

#[cfg(not(debug_assertions))]
fn initial_seed(_proxy: &tao::event_loop::EventLoopProxy<UserEvent>) -> domain::models::Data {
    service::store::default_data()
}

fn main() {
    std::panic::set_hook(Box::new(|info| log_error(&format!("[panic] {info}"))));

    // `--mcp`：由 MCP client 啟動，透過 stdio 提供工具。沒有這個參數時行為與以前完全相同。
    // MCP 模式下 stdout 只能有協定內容，這個檔案的訊息全部走 stderr。
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    let mcp = match api::mcp::parse_args(&cli_args) {
        Ok(opts) => opts,
        Err(msg) => {
            log_error(&format!("[startup] {msg}"));
            std::process::exit(2);
        }
    };

    let db_path = require_env_path(ENV_DB_PATH);
    let webviews_dir = require_env_path(ENV_WEBVIEWS_DIR);
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).expect("無法建立資料庫所在的資料夾");
    }
    std::fs::create_dir_all(&webviews_dir).expect("無法建立 webviews 資料夾");

    // 同一份資料不可同時給兩個程式用。鎖在程式結束前都要拿著。
    let _lock = match infra::instance::lock(&webviews_dir) {
        Ok(f) => f,
        Err(e) => {
            log_error(&e);
            std::process::exit(1);
        }
    };

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let seed = initial_seed(&proxy);

    // MCP 在自己的執行緒讀 stdin；WebView 只能在主執行緒操作，所以工具呼叫以 UserEvent 交給主迴圈。
    // stdin 關閉（client 結束）時通知主迴圈結束程式。
    if let Some(opts) = mcp {
        let call_proxy = proxy.clone();
        let server = std::sync::Arc::new(api::mcp::stdio::Server::new(
            opts.vision,
            api::mcp::stdio::CALL_TIMEOUT,
            Box::new(move |call| call_proxy.send_event(UserEvent::Mcp(call)).is_ok()),
        ));
        let closed_proxy = proxy.clone();
        std::thread::spawn(move || {
            api::mcp::stdio::serve(server, std::io::stdin().lock(), std::io::stdout());
            let _ = closed_proxy.send_event(UserEvent::McpClosed);
        });
    }

    let builder = WindowBuilder::new()
        // 工作列與視窗清單上不顯示應用程式名稱。
        .with_title("")
        // 標題列由 shell 自繪（原生標題列放不進自訂按鈕）。
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1100.0, 700.0))
        // 再小標題列的按鈕會擠不下。
        .with_min_inner_size(LogicalSize::new(480.0, 240.0));
    // 保留左、右、下的原生縮放邊框、陰影與 Snap（上緣由標題列處理）。
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true)
    };
    let window = builder
        .build(&event_loop)
        .expect("無法建立主視窗");

    let mut host = Host::new(window, proxy, db_path, webviews_dir, seed, mcp.is_some());

    // Linux 的 Ctrl+Tab、Ctrl+W、Ctrl+方向鍵在 Host 裡用 GTK 攔截，這裡不處理。
    #[cfg(not(target_os = "linux"))]
    let mut modifiers = tao::keyboard::ModifiersState::empty();

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => host.on_resize(),
            // DPI 變了（換螢幕、進出全螢幕）邏輯尺寸跟著變，要重排，否則底部露黑帶。
            Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } => host.on_resize(),
            // F11：切換全螢幕。按住不放的重複按鍵不算（防彈跳在 toggle_fullscreen 裡）。
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. }
                if key.physical_key == KeyCode::F11 && key.state == ElementState::Pressed && !key.repeat =>
            {
                host.toggle_fullscreen()
            }
            // Ctrl+Tab：焦點在視窗本身時走這裡（焦點在 WebView 裡時由 Host 的監聽處理）。
            #[cfg(not(target_os = "linux"))]
            Event::WindowEvent { event: WindowEvent::ModifiersChanged(m), .. } => modifiers = m,
            #[cfg(not(target_os = "linux"))]
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. }
                if key.physical_key == KeyCode::Tab && key.state == ElementState::Pressed && !key.repeat && modifiers.control_key() && !modifiers.alt_key() =>
            {
                host.on_user_event(UserEvent::CyclePane { back: modifiers.shift_key() })
            }
            // Ctrl+W：同上。用 logical_key 才會跟著鍵盤配置走（和 WebView2 的虛擬鍵碼一致）。
            #[cfg(not(target_os = "linux"))]
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. }
                if matches!(&key.logical_key, tao::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("w"))
                    && key.state == ElementState::Pressed
                    && !key.repeat
                    && modifiers.control_key()
                    && !modifiers.alt_key()
                    && !modifiers.shift_key() =>
            {
                host.on_user_event(UserEvent::CloseCurrent)
            }
            // Ctrl+方向鍵：同上。
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. }
                if matches!(key.physical_key, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown) =>
            {
                use service::layout::Direction;
                let dir = match key.physical_key {
                    KeyCode::ArrowLeft => Direction::Left,
                    KeyCode::ArrowRight => Direction::Right,
                    KeyCode::ArrowUp => Direction::Up,
                    _ => Direction::Down,
                };
                let ctrl_only = modifiers.control_key() && !modifiers.alt_key() && !modifiers.shift_key() && !modifiers.super_key();
                let verdict = api::host::ARROWS.with_borrow_mut(|a| match key.state {
                    ElementState::Pressed => a.press(dir, ctrl_only),
                    _ => a.release(dir),
                });
                if let service::shortcut::Verdict::Move(dir) = verdict {
                    host.on_user_event(UserEvent::MovePane(dir));
                }
            }
            Event::UserEvent(UserEvent::McpClosed | UserEvent::CloseWindow) => *control_flow = ControlFlow::Exit,
            Event::UserEvent(ev) => host.on_user_event(ev),
            _ => {}
        }
    });
}
