use super::{Image, Measure, MAX_EDGE};
use crate::api::ipc::UserEvent;
use crate::infra::page_runtime;
use crate::service::automation::keys::KeySpec;
use base64::Engine;
use serde_json::json;
use tao::event_loop::EventLoopProxy;
use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};
use wry::{WebView, WebViewExtUnix};

fn run(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, script: String) {
    let proxy = proxy.clone();
    let _ = wv.evaluate_script_with_callback(&script, move |raw| {
        let _ = proxy.send_event(UserEvent::McpScript(token, raw));
    });
}

pub fn press(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, k: &KeySpec) {
    let args = json!({ "key": k.key, "code": k.code, "vk": k.vk, "text": k.text, "modifiers": k.modifiers });
    run(wv, proxy, token, page_runtime::call("press_key", args));
}

pub fn click(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, x: f64, y: f64) {
    run(wv, proxy, token, page_runtime::call("click_at", json!({ "x": x, "y": y })));
}

pub fn capture(wv: &WebView, proxy: &EventLoopProxy<UserEvent>, token: u64, _measure: &Measure) {
    let proxy = proxy.clone();
    wv.webview().snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, None::<&gtk::gio::Cancellable>, move |result| {
        let image = result.map_err(|e| format!("截圖失敗：{e}")).and_then(encode);
        let _ = proxy.send_event(UserEvent::McpImage(token, image));
    });
}

/// 轉成 PNG，長邊超過上限就縮小。
fn encode(surface: cairo::Surface) -> Result<Image, String> {
    let fail = |e: &dyn std::fmt::Display| format!("截圖失敗：{e}");
    let src = cairo::ImageSurface::try_from(surface).map_err(|_| "截圖失敗：不是影像".to_string())?;
    let (w, h) = (f64::from(src.width()), f64::from(src.height()));
    if w < 1.0 || h < 1.0 {
        return Err("截圖失敗：頁面沒有大小".to_string());
    }
    let scale = (MAX_EDGE / w.max(h)).min(1.0);
    let (width, height) = ((w * scale).round() as i32, (h * scale).round() as i32);
    let out = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).map_err(|e| fail(&e))?;
    let cr = cairo::Context::new(&out).map_err(|e| fail(&e))?;
    cr.scale(scale, scale);
    cr.set_source_surface(&src, 0.0, 0.0).map_err(|e| fail(&e))?;
    cr.paint().map_err(|e| fail(&e))?;
    drop(cr);
    let mut png = Vec::new();
    out.write_to_png(&mut png).map_err(|e| fail(&e))?;
    let data = base64::engine::general_purpose::STANDARD.encode(png);
    Ok(Image { data, width: width as u32, height: height as u32 })
}
