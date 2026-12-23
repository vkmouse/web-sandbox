//! Windows 的 Win+方向鍵。這組按鍵是系統的 Snap，WebView2 的 `AcceleratorKeyPressed` 與 tao 視窗都收不到，
//! 要用低階鍵盤 hook 在系統處理之前攔下。只在本程式是前景視窗、且只按著 Win 時攔。
//! **尚未在 Windows 實機測試。**
use crate::service::layout::Direction;

#[derive(Debug, PartialEq)]
enum Verdict {
    /// 不處理，交給系統。
    Pass,
    /// 吞掉（重複按鍵、或先前吞掉那次的放開）。
    Swallow,
    /// 吞掉並移動窗格。
    Move(Direction),
}

/// `swallowed`：目前被吞掉、還沒放開的方向鍵（一鍵一個 bit）。
/// `active`：本程式在前景、按著 Win、沒按 Ctrl／Alt／Shift。
fn decide(swallowed: &mut u8, vk: u32, down: bool, active: bool) -> Verdict {
    // VK_LEFT、VK_UP、VK_RIGHT、VK_DOWN 是 0x25..=0x28。
    let dir = match vk {
        0x25 => Direction::Left,
        0x26 => Direction::Up,
        0x27 => Direction::Right,
        0x28 => Direction::Down,
        _ => return Verdict::Pass,
    };
    let bit = 1u8 << (vk - 0x25);
    let held = *swallowed & bit != 0;
    if down && active {
        *swallowed |= bit;
        return if held { Verdict::Swallow } else { Verdict::Move(dir) };
    }
    // 放開，或不歸我們的按下（也清掉漏接放開事件留下的記錄）。
    *swallowed &= !bit;
    if held && !down {
        Verdict::Swallow
    } else {
        Verdict::Pass
    }
}

#[cfg(windows)]
pub use hook::install;

#[cfg(windows)]
mod hook {
    use super::{decide, Verdict};
    use crate::api::ipc::UserEvent;
    use crate::infra::debug::dlog;
    use std::cell::{Cell, RefCell};
    use tao::event_loop::EventLoopProxy;
    use tao::platform::windows::WindowExtWindows;
    use tao::window::Window;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL,
        VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, SetWindowsHookExW, HC_ACTION, KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
    };

    // hook 的回呼沒有自訂參數；回呼固定在安裝它的執行緒（主迴圈）執行。
    thread_local! {
        static TARGET: RefCell<Option<(EventLoopProxy<UserEvent>, isize)>> = const { RefCell::new(None) };
        static SWALLOWED: Cell<u8> = const { Cell::new(0) };
    }

    /// 裝上 hook，存活到程式結束。要在有訊息迴圈的主執行緒呼叫。
    pub fn install(window: &Window, proxy: &EventLoopProxy<UserEvent>) {
        TARGET.with(|t| *t.borrow_mut() = Some((proxy.clone(), window.hwnd() as isize)));
        // SAFETY: 回呼是 'static 的函式；低階鍵盤 hook 不需要模組 handle。
        if let Err(e) = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), None, 0) } {
            dlog!("[host] 無法監聽 Win+方向鍵: {e}");
        }
    }

    fn held(vk: VIRTUAL_KEY) -> bool {
        // SAFETY: 只讀取按鍵狀態。
        unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
    }

    /// Win 按下到放開之間如果沒有「看得到」的按鍵，系統會打開開始功能表；送一個沒有用途的鍵碼蓋掉。
    fn mask_win_key() {
        let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), dwFlags: flags, ..Default::default() } },
        };
        // SAFETY: 結構大小與型別一致。
        unsafe { SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32) };
    }

    unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY: HC_ACTION 時 lparam 指向 KBDLLHOOKSTRUCT。
            let vk = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let verdict = TARGET.with(|t| {
                let t = t.borrow();
                let Some((proxy, hwnd)) = t.as_ref() else { return Verdict::Pass };
                // SAFETY: 只讀取前景視窗。
                let active = unsafe { GetForegroundWindow() }.0 as isize == *hwnd
                    && (held(VK_LWIN) || held(VK_RWIN))
                    && !held(VK_CONTROL)
                    && !held(VK_MENU)
                    && !held(VK_SHIFT);
                let mut swallowed = SWALLOWED.get();
                let verdict = decide(&mut swallowed, vk, down, active);
                SWALLOWED.set(swallowed);
                if let Verdict::Move(dir) = verdict {
                    let _ = proxy.send_event(UserEvent::MovePane(dir));
                }
                verdict
            });
            match verdict {
                Verdict::Pass => {}
                Verdict::Swallow => return LRESULT(1),
                Verdict::Move(_) => {
                    mask_win_key();
                    return LRESULT(1);
                }
            }
        }
        // SAFETY: 原樣傳給下一個 hook。
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_with_win_move_once_until_released() {
        let mut s = 0;
        for (vk, dir) in [(0x25, Direction::Left), (0x26, Direction::Up), (0x27, Direction::Right), (0x28, Direction::Down)] {
            assert_eq!(decide(&mut s, vk, true, true), Verdict::Move(dir));
            assert_eq!(decide(&mut s, vk, true, true), Verdict::Swallow);
            // Win 先放開、方向鍵後放開：放開事件一樣吞掉。
            assert_eq!(decide(&mut s, vk, false, false), Verdict::Swallow);
        }
        assert_eq!(s, 0);
    }

    #[test]
    fn everything_else_reaches_the_system() {
        let mut s = 0;
        assert_eq!(decide(&mut s, 0x25, true, false), Verdict::Pass);
        assert_eq!(decide(&mut s, 0x25, false, false), Verdict::Pass);
        assert_eq!(decide(&mut s, 0x4C, true, true), Verdict::Pass);
        // 漏接放開事件後，下一次一般的方向鍵不受影響。
        decide(&mut s, 0x25, true, true);
        assert_eq!(decide(&mut s, 0x25, true, false), Verdict::Pass);
        assert_eq!(decide(&mut s, 0x25, false, false), Verdict::Pass);
    }
}
