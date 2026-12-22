//! 窗格版面：只有 1／2／4 三種，固定均分。座標都是視窗內的邏輯像素。
use serde::Serialize;

pub const BAR_W: f64 = 48.0;
pub const STATUS_H: f64 = 24.0;
pub const URL_H: f64 = 24.0;
const GAP: f64 = 1.0;

#[derive(Clone, Copy, Debug, Serialize)]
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

/// 每個窗格（含網址列）的矩形。
pub fn pane_rects(win_w: f64, win_h: f64, count: usize) -> Vec<Rect> {
    let aw = (win_w - BAR_W).max(0.0);
    let ah = (win_h - STATUS_H).max(0.0);
    match count {
        2 => {
            let cw = ((aw - GAP) / 2.0).floor();
            vec![
                r(BAR_W, 0.0, cw, ah),
                r(BAR_W + cw + GAP, 0.0, aw - cw - GAP, ah),
            ]
        }
        4 => {
            let cw = ((aw - GAP) / 2.0).floor();
            let ch = ((ah - GAP) / 2.0).floor();
            let (x2, y2) = (BAR_W + cw + GAP, ch + GAP);
            vec![
                r(BAR_W, 0.0, cw, ch),
                r(x2, 0.0, aw - cw - GAP, ch),
                r(BAR_W, y2, cw, ah - y2),
                r(x2, y2, aw - cw - GAP, ah - y2),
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
