//! Ctrl+方向鍵（移動窗格）的按鍵判定，Linux 與 Windows 共用。
use crate::service::layout::Direction;

#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// 不處理，照常傳下去。
    Pass,
    /// 吞掉（按住不放的重複按鍵、或先前吞掉那次的放開）。
    Swallow,
    /// 吞掉並移動窗格。
    Move(Direction),
}

/// 目前被吞掉、還沒放開的方向鍵（一鍵一個 bit）。
#[derive(Default)]
pub struct Arrows(u8);

impl Arrows {
    /// `ctrl_only`：按著 Ctrl，且沒按 Alt、Shift、Win。
    pub fn press(&mut self, dir: Direction, ctrl_only: bool) -> Verdict {
        let bit = 1u8 << dir as u8;
        let held = self.0 & bit != 0;
        if ctrl_only {
            self.0 |= bit;
            if held { Verdict::Swallow } else { Verdict::Move(dir) }
        } else {
            // 不歸我們的按下，順便清掉漏接放開事件留下的記錄。
            self.0 &= !bit;
            Verdict::Pass
        }
    }

    /// 按下時吞掉的鍵，放開也要吞（即使 Ctrl 已先放開），網頁才不會收到落單的 keyup。
    pub fn release(&mut self, dir: Direction) -> Verdict {
        let bit = 1u8 << dir as u8;
        let held = self.0 & bit != 0;
        self.0 &= !bit;
        if held { Verdict::Swallow } else { Verdict::Pass }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Down, Left, Right, Up};

    #[test]
    fn ctrl_arrows_move_once_until_released() {
        let mut a = Arrows::default();
        for dir in [Left, Right, Up, Down] {
            assert_eq!(a.press(dir, true), Verdict::Move(dir));
            assert_eq!(a.press(dir, true), Verdict::Swallow);
            assert_eq!(a.release(dir), Verdict::Swallow);
            assert_eq!(a.release(dir), Verdict::Pass);
            assert_eq!(a.press(dir, true), Verdict::Move(dir));
            a.release(dir);
        }
    }

    #[test]
    fn other_combinations_pass_through() {
        let mut a = Arrows::default();
        assert_eq!(a.press(Left, false), Verdict::Pass);
        assert_eq!(a.release(Left), Verdict::Pass);
        // 漏接放開事件後，下一次一般的方向鍵不受影響。
        a.press(Left, true);
        assert_eq!(a.press(Left, false), Verdict::Pass);
        assert_eq!(a.release(Left), Verdict::Pass);
    }

    #[test]
    fn each_arrow_is_tracked_separately() {
        let mut a = Arrows::default();
        assert_eq!(a.press(Left, true), Verdict::Move(Left));
        assert_eq!(a.press(Up, true), Verdict::Move(Up));
        assert_eq!(a.release(Left), Verdict::Swallow);
        assert_eq!(a.press(Up, true), Verdict::Swallow);
    }
}
