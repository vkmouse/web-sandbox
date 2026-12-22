//! 窗格版面：只有 1／2／4 三種，固定均分。座標都是視窗內的邏輯像素。
use serde::Serialize;

pub const BAR_W: f64 = 48.0;
/// 側邊欄展開（顯示名稱）時的寬度。
pub const BAR_W_OPEN: f64 = 220.0;
pub const STATUS_H: f64 = 24.0;
pub const URL_H: f64 = 24.0;
const GAP: f64 = 1.0;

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

/// 每個窗格（含網址列）的矩形。視窗再小，寬高也不會是負的（GTK 會把負數當成「未設定」）。
pub fn pane_rects(win_w: f64, win_h: f64, count: usize) -> Vec<Rect> {
    let aw = (win_w - BAR_W).max(0.0);
    let ah = (win_h - STATUS_H).max(0.0);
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

/// 窗格扣掉 24px 網址列後，頁面 WebView 佔的矩形。
pub fn page_rect(pane: Rect) -> Rect {
    r(pane.x, pane.y + URL_H, pane.w, (pane.h - URL_H).max(0.0))
}

/// 容得下 n 個 profile 的最小版面。
pub fn fit_count(n: usize) -> usize {
    match n {
        0 | 1 => 1,
        2 => 2,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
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
    fn one_pane_fills_area_beside_bar_above_status() {
        let p = &pane_rects(1100.0, 700.0, 1)[0];
        assert_eq!(*p, Rect { x: BAR_W, y: 0.0, w: 1100.0 - BAR_W, h: 700.0 - STATUS_H });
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
                    assert!(a.x + a.w <= w + 0.001 && a.y + a.h <= h - STATUS_H + 0.001, "{n} {w}x{h} #{i}");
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
    fn page_rect_leaves_room_for_url_bar() {
        let pane = r(48.0, 10.0, 300.0, 200.0);
        let p = page_rect(pane);
        assert_eq!(p, r(48.0, 10.0 + URL_H, 300.0, 200.0 - URL_H));
        assert_eq!(page_rect(r(0.0, 0.0, 50.0, 10.0)).h, 0.0);
    }

    #[test]
    fn fit_count_picks_smallest_layout() {
        assert_eq!(
            [0, 1, 2, 3, 4, 9].map(fit_count),
            [1, 1, 2, 4, 4, 4]
        );
    }
}
