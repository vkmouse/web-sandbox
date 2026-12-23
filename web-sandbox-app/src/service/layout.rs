//! 窗格版面：只有 1／2／4 三種，固定均分。座標都是視窗內的邏輯像素。
use serde::Serialize;

pub const BAR_W: f64 = 64.0;
/// 側邊欄展開（顯示名稱）時的寬度。
pub const BAR_W_OPEN: f64 = 220.0;
pub const URL_H: f64 = 24.0;
/// 自繪標題列高度（全螢幕時不顯示）。
pub const TITLE_H: f64 = 32.0;
const GAP: f64 = 1.0;
/// 窗格邊框寬度。邊框由 shell 畫，頁面 WebView 要讓出左、右、下緣才看得到。
const BORDER: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

pub fn full(win_w: f64, win_h: f64) -> Rect {
    r(0.0, 0.0, win_w, win_h)
}

/// Ctrl+方向鍵的方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// 把選取的窗格往 `dir` 移動，回傳新的（格數, 選取格, 各格內容）；`None` 表示不動。
/// 格子順序：2 格是左、右；4 格是左上、右上、左下、右下。空格跟有內容的格子規則相同。
/// - 1 格：左右分成 2 格，內容跟著到那一側；上下不動。
/// - 2 格：左右與另一格交換；上下分成 4 格，兩格留在同一列。
/// - 4 格：左右與相鄰格交換；上列往上、下列往下回到 1 格，選取格內容成為唯一窗格，
///   其他格的 bookmark 退到背景（頁面保留、只是隱藏，同縮小版面）；上列往下、下列往上與相鄰格交換。
/// 左右往邊界推不動。
pub fn move_selected<T: Copy>(count: usize, focus: usize, panes: [Option<T>; 4], dir: Direction) -> Option<(usize, usize, [Option<T>; 4])> {
    use Direction::{Down, Left, Right, Up};
    let mut next = [None; 4];
    match (count, dir) {
        (1, Left | Right) => {
            let to = usize::from(dir == Right);
            next[to] = panes[0];
            Some((2, to, next))
        }
        (2, Up | Down) => {
            let row = if dir == Down { 2 } else { 0 };
            next[row] = panes[0];
            next[row + 1] = panes[1];
            Some((4, row + focus, next))
        }
        (4, Up) if focus < 2 => {
            next[0] = panes[focus];
            Some((1, 0, next))
        }
        (4, Down) if focus >= 2 => {
            next[0] = panes[focus];
            Some((1, 0, next))
        }
        (2, Left | Right) | (4, _) => {
            // 格號的 bit 0 是欄、bit 1 是列。
            let bit = if matches!(dir, Left | Right) { 1 } else { 2 };
            if (focus & bit != 0) == matches!(dir, Right | Down) {
                return None;
            }
            next = panes;
            next.swap(focus, focus ^ bit);
            Some((count, focus ^ bit, next))
        }
        _ => None,
    }
}

/// 每個窗格（含網址列）的矩形。視窗再小，寬高也不會是負的（GTK 會把負數當成「未設定」）。
pub fn pane_rects(win_w: f64, win_h: f64, count: usize) -> Vec<Rect> {
    let aw = (win_w - BAR_W).max(0.0);
    let ah = win_h.max(0.0);
    let half = |total: f64| ((total - GAP) / 2.0).floor().max(0.0);
    let rest = |total: f64, first: f64| (total - first - GAP).max(0.0);
    match count {
        2 => {
            let cw = half(aw);
            vec![r(BAR_W, 0.0, cw, ah), r(BAR_W + cw + GAP, 0.0, rest(aw, cw), ah)]
        }
        4 => {
            let (cw, ch) = (half(aw), half(ah));
            let (x2, y2) = (BAR_W + cw + GAP, ch + GAP);
            vec![
                r(BAR_W, 0.0, cw, ch),
                r(x2, 0.0, rest(aw, cw), ch),
                r(BAR_W, y2, cw, rest(ah, ch)),
                r(x2, y2, rest(aw, cw), rest(ah, ch)),
            ]
        }
        _ => vec![r(BAR_W, 0.0, aw, ah)],
    }
}

/// 窗格扣掉 24px 網址列與邊框後，頁面 WebView 佔的矩形。
pub fn page_rect(pane: Rect) -> Rect {
    r(pane.x + BORDER, pane.y + URL_H, (pane.w - 2.0 * BORDER).max(0.0), (pane.h - URL_H - BORDER).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    /// 完整轉換表。A 是選取格原本的內容，`.` 是空格；`-` 是不動。欄位順序：左、右、上、下。
    #[test]
    fn move_selected_covers_every_state_and_direction() {
        use Direction::{Down, Left, Right, Up};
        let table: [(&str, usize, [&str; 4]); 7] = [
            ("A", 0, ["A.:0", ".A:1", "-", "-"]),
            ("AB", 0, ["-", "BA:1", "AB..:0", "..AB:2"]),
            ("BA", 1, ["AB:0", "-", "BA..:1", "..BA:3"]),
            ("ABCD", 0, ["-", "BACD:1", "A:0", "CBAD:2"]),
            ("BACD", 1, ["ABCD:0", "-", "A:0", "BDCA:3"]),
            ("BCAD", 2, ["-", "BCDA:3", "ACBD:0", "A:0"]),
            ("BCDA", 3, ["BCAD:2", "-", "BADC:1", "A:0"]),
        ];
        let parse = |s: &str| {
            let mut panes = [None; 4];
            for (slot, c) in panes.iter_mut().zip(s.chars()) {
                *slot = (c != '.').then_some(c);
            }
            panes
        };
        for (from, focus, row) in table {
            for (dir, want) in [Left, Right, Up, Down].into_iter().zip(row) {
                let got = move_selected(from.len(), focus, parse(from), dir);
                let want = want.split_once(':').map(|(s, f)| (s.len(), f.parse().unwrap(), parse(s)));
                assert_eq!(got, want, "{from} 選取 {focus} {dir:?}");
            }
        }
    }

    #[test]
    fn move_selected_keeps_content_and_focus_rules_with_empty_panes() {
        let (count, focus, panes) = move_selected(2, 1, [Some(1), None, None, None], Direction::Left).unwrap();
        assert_eq!((count, focus, panes), (2, 0, [None, Some(1), None, None]));
        assert_eq!(move_selected::<u32>(1, 0, [None; 4], Direction::Right), Some((2, 1, [None; 4])));
    }

    #[test]
    fn pane_count_matches_layout() {
        for n in [1, 2, 4] {
            assert_eq!(pane_rects(1100.0, 700.0, n).len(), n);
        }
    }

    #[test]
    fn unknown_count_falls_back_to_one_pane() {
        assert_eq!(pane_rects(1100.0, 700.0, 3), pane_rects(1100.0, 700.0, 1));
        assert_eq!(pane_rects(1100.0, 700.0, 0).len(), 1);
    }

    #[test]
    fn one_pane_fills_area_beside_bar() {
        let p = &pane_rects(1100.0, 700.0, 1)[0];
        assert_eq!(*p, Rect { x: BAR_W, y: 0.0, w: 1100.0 - BAR_W, h: 700.0 });
    }

    #[test]
    fn two_panes_split_left_right_evenly() {
        let p = pane_rects(1100.0, 700.0, 2);
        assert_eq!(p[0].x, BAR_W);
        assert_eq!(p[0].y, p[1].y);
        assert_eq!(p[0].h, p[1].h);
        assert!((p[0].w - p[1].w).abs() <= 1.0);
        assert_eq!(p[1].x, p[0].x + p[0].w + GAP);
    }

    #[test]
    fn four_panes_are_two_by_two() {
        let p = pane_rects(1100.0, 700.0, 4);
        assert_eq!(p[0].y, p[1].y);
        assert_eq!(p[2].y, p[3].y);
        assert_eq!(p[0].x, p[2].x);
        assert_eq!(p[1].x, p[3].x);
        assert!(p[2].y > p[0].y);
        assert!(p[1].x > p[0].x);
    }

    #[test]
    fn panes_never_overlap_and_stay_inside_area() {
        for n in [1, 2, 4] {
            for (w, h) in [(1100.0, 700.0), (1280.0, 960.0), (801.0, 533.0), (200.0, 100.0)] {
                let panes = pane_rects(w, h, n);
                for (i, a) in panes.iter().enumerate() {
                    assert!(a.x >= BAR_W && a.y >= 0.0, "{n} {w}x{h} #{i}");
                    assert!(a.x + a.w <= w + 0.001 && a.y + a.h <= h + 0.001, "{n} {w}x{h} #{i}");
                    for b in &panes[i + 1..] {
                        assert!(!overlap(*a, *b), "{n} {w}x{h}");
                    }
                }
            }
        }
    }

    #[test]
    fn tiny_window_never_goes_negative() {
        for n in [1, 2, 4] {
            for p in pane_rects(10.0, 10.0, n) {
                assert!(p.w >= 0.0 && p.h >= 0.0);
            }
        }
    }

    #[test]
    fn page_rect_leaves_room_for_url_bar_and_border() {
        let pane = r(48.0, 10.0, 300.0, 200.0);
        let p = page_rect(pane);
        assert_eq!(p, r(49.0, 10.0 + URL_H, 298.0, 200.0 - URL_H - 1.0));
        let tiny = page_rect(r(0.0, 0.0, 1.0, 10.0));
        assert_eq!((tiny.w, tiny.h), (0.0, 0.0));
    }
}
