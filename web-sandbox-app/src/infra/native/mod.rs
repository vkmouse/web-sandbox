//! 腳本做不到的事：真的按鍵與滑鼠點擊、截圖。
//! Windows 走 WebView2 的 CDP（`windows.rs`，只在開發機以外編譯，尚未實測）；
//! Linux 沒有 CDP，用 WebKitGTK 截圖、用頁面腳本模擬按鍵與點擊（`linux.rs`）。
use crate::service::automation::keys::KeySpec;

#[cfg(any(windows, test))]
pub mod win_snap;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{capture, click, press};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{capture, click, press};

/// 截圖長邊的上限（像素）。
pub const MAX_EDGE: f64 = 1280.0;

/// 截圖時的頁面大小與捲動位置（`runtime.js` 的 `measure`）。
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Measure {
    pub w: f64,
    pub h: f64,
    pub sx: f64,
    pub sy: f64,
    pub dpr: f64,
    pub url: String,
}

#[derive(Debug, PartialEq)]
pub struct Image {
    /// PNG 的 base64。
    pub data: String,
    pub width: u32,
    pub height: u32,
}

/// 原生動作。結果用與頁面腳本相同的事件送回。
#[derive(Clone, Debug, PartialEq)]
pub enum Native {
    Key(KeySpec),
    /// CSS 座標。
    Click { x: f64, y: f64 },
}
