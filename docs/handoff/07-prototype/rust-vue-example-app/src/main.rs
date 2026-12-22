// Windows release 版走 GUI subsystem，執行時不會跟著開出 terminal。
#![cfg_attr(windows, windows_subsystem = "windows")]

mod api;
mod domain;
mod infra;
mod service;

use api::host::Host;
use api::ipc::UserEvent;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::keyboard::KeyCode;
use tao::window::WindowBuilder;

const APP_NAME: &str = "multi-profile-poc";

/// F11 防彈跳時間。
const F11_DEBOUNCE: Duration = Duration::from_millis(300);

/// 資料夾（state.json 與各 profile 的瀏覽資料）必須由環境變數指定，不做任何 fallback。
const ENV_DATA_DIR: &str = "RUST_VUE_EXAMPLE_DATA_DIR";

fn require_env_path(key: &str) -> PathBuf {
    match std::env::var(key) {
        Ok(val) if !val.is_empty() => PathBuf::from(val),
        _ => {
            eprintln!("[startup] 缺少必要的環境變數 {key}，程式無法啟動。");
            std::process::exit(1);
        }
    }
}

fn main() {
    let data_root = require_env_path(ENV_DATA_DIR);
    std::fs::create_dir_all(&data_root).expect("無法建立資料夾");
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let debug = std::env::var("POC_DEBUG").is_ok();
    infra::fixture::start(if debug { Some(proxy.clone()) } else { None });

    let window = WindowBuilder::new()
        .with_title(APP_NAME)
        .with_inner_size(LogicalSize::new(1100.0, 700.0))
        .build(&event_loop)
        .expect("無法建立主視窗");

    if debug {
        let p = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(6));
            let _ = p.send_event(UserEvent::Dump);
        });
    }

    let mut host = Host::new(window, proxy, data_root);
    let mut last_f11 = Instant::now() - F11_DEBOUNCE;

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => host.on_resize(),
            // F11：切換全螢幕。
            // 按住不放的重複按鍵不算；另外 300ms 內的第二次按下也忽略（防彈跳）：
            // 實測按一次會收到「按下、放開、再按下」，不防的話會「進入又立刻離開」。
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. }
                if key.physical_key == KeyCode::F11 && key.state == ElementState::Pressed && !key.repeat =>
            {
                if last_f11.elapsed() >= F11_DEBOUNCE {
                    last_f11 = Instant::now();
                    host.toggle_fullscreen()
                }
            }
            Event::UserEvent(ev) => host.on_user_event(ev),
            _ => {}
        }
    });
}
