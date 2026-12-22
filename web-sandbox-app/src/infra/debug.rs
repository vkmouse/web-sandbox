//! 除錯開關：只存在於 debug 建置（`cfg(debug_assertions)`）。設了環境變數 `WEB_SANDBOX_DEBUG` 才會有額外的 log、
//! 測試用的本機頁面伺服器與除錯通道。
//!
//! release 建置的 `enabled()` 固定是 `false`，不讀環境變數，除錯通道（`infra/fixture.rs`）也不會編進執行檔，
//! 所以正式版即使環境裡有這個變數，也不會開任何本機連接埠、不會略過匯出入的檔案對話框。

#[cfg(debug_assertions)]
pub const ENV: &str = "WEB_SANDBOX_DEBUG";

#[cfg(debug_assertions)]
pub fn enabled() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os(ENV).is_some())
}

#[cfg(not(debug_assertions))]
pub const fn enabled() -> bool {
    false
}

/// 只在除錯模式印出。
macro_rules! dlog {
    ($($t:tt)*) => {
        if $crate::infra::debug::enabled() {
            eprintln!($($t)*);
        }
    };
}
pub(crate) use dlog;
