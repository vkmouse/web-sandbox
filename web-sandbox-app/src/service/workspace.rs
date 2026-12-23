//! Workspace：視窗內「畫面上有什麼」的狀態與規則，不碰任何 WebView，所以可以直接單元測試。
//!
//! 核心概念：窗格顯示的是 **bookmark**，窗格與 profile 沒有直接關係。
//! profile 只決定 bookmark 的頁面用哪一組 cookie 與登入狀態。
//!
//! - 每個 bookmark 最多一個頁面，第一次被點才建立；不在窗格裡的頁面留在背景（隱藏，保留狀態）。
//! - 同一個 bookmark 不會同時出現在兩個窗格。
//!
//! Host 收到指令後呼叫這裡的方法；這裡改完狀態，回傳 `Effects` 告訴 Host 要對 WebView 做什麼
//! （重新擺放、建立或移除頁面、導向新網址、顯示或隱藏彈出層、把焦點還給頁面）。
use crate::service::automation::address;
use crate::service::layout::{self, Direction, Rect};
use crate::service::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// 版面最多 4 格。
const MAX_PANES: usize = 4;

/// 設定面板的兩個分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Bookmarks,
    Profiles,
}

/// 設定面板右側正在看哪一項（項目屬於目前的分類：Bookmarks 分類是 bookmark，Profiles 分類是 profile）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Selected {
    /// 清單是空的，沒有東西可看。
    None,
    /// 正在建立新項目。草稿只存在前端，按「建立」才會送來驗證與存檔。
    /// `profile_id` 是新 bookmark 預設選的 profile（Profiles 分類永遠是 None）。
    New { profile_id: Option<u32> },
    /// 已存在的項目。
    Item { id: u32 },
}

/// 刪除確認框：疊在設定面板上，存在 Rust 端，所以按取消不會丟掉面板的選取狀態。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Confirm {
    pub title: String,
    pub message: String,
    pub pending: Pending,
}

/// 設定面板（左側 ⚙ 進來），也是目前唯一的彈出層：左邊分類與清單、右邊詳細資料，仿 VS Code 的 Profiles 編輯器。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overlay {
    pub tab: Tab,
    pub selected: Selected,
    /// 最近一次失敗的驗證訊息，顯示在詳細資料區；任何選取動作都會清掉。
    pub error: Option<String>,
    /// 匯出／匯入的進度或結果；任何選取動作都會清掉。
    pub notice: Option<String>,
    /// 匯出／匯入進行中：面板不接受操作。
    pub busy: bool,
    /// 有值時，Esc／取消只會先關掉確認框。
    pub confirm: Option<Confirm>,
}

/// 「確認」按下去要做的事。存在 Rust 端，前端只能說「確認」，不能指定要刪什麼。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Pending {
    DeleteBookmark { id: u32 },
    DeleteProfile { id: u32 },
}

/// 狀態改變後 Host 要做的事。全部欄位預設為「不用做」。
/// 執行順序：移除頁面 → 移除 profile 資料 → 建立頁面 → 導向網址 → 重新擺放。
#[derive(Debug, Default, PartialEq)]
pub struct Effects {
    /// 窗格內容或版面變了，要重新擺放所有頁面。
    pub relayout: bool,
    /// 已存在的頁面導向新網址（bookmark id, 網址）。
    pub load: Option<(u32, String)>,
    /// 建立這個 bookmark 的頁面（用它所屬 profile 的瀏覽資料，載入 bookmark 的網址）。
    pub add_page: Option<u32>,
    /// 關掉這些 bookmark 的頁面。
    pub remove_pages: Vec<u32>,
    /// 這個 profile 被刪了（id、data_dir），它的瀏覽資料可以釋放（必定在它的頁面都移除之後）。
    /// profile 已經從 store 移除，所以資料夾名稱要隨效果一起帶出來。
    pub remove_profile: Option<(u32, String)>,
    /// Some(true) 顯示彈出層、Some(false) 隱藏。
    pub overlay_visible: Option<bool>,
    /// 把鍵盤焦點交給選取窗格的頁面。
    pub focus_page: bool,
    /// 把鍵盤焦點交給主介面（網址列輸入中）。
    pub focus_shell: bool,
}

#[derive(Serialize)]
struct PaneInfo {
    index: usize,
    bookmark_id: Option<u32>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    url: String,
}

pub struct Workspace {
    pub store: Store,
    /// 每個窗格放哪個 bookmark；只有前 `count` 格有效。
    panes: [Option<u32>; MAX_PANES],
    count: usize,
    focus: usize,
    overlay: Option<Overlay>,
    /// 已經建立頁面的 bookmark（在窗格或在背景）。
    loaded: HashSet<u32>,
    /// AI（MCP）目前操作的 bookmark。跟使用者選取的窗格 `focus` 分開記；一定是已建立頁面的 bookmark。
    mcp_target: Option<u32>,
    /// 頁面目前的網址（載入完成時由 Host 回報）。
    urls: HashMap<u32, String>,
    size: (f64, f64),
    /// 側邊欄是否展開。啟動時展開，不存檔。
    bar_open: bool,
    /// 全螢幕時只顯示網頁：側邊欄、網址列都不留位置。
    fullscreen: bool,
    /// 視窗是否最大化（標題列的圖示要跟著換）。
    maximized: bool,
}

impl Workspace {
    pub fn new(store: Store, size: (f64, f64)) -> Workspace {
        Workspace { store, panes: [None; MAX_PANES], count: 1, focus: 0, overlay: None, loaded: HashSet::new(), mcp_target: None, urls: HashMap::new(), size, bar_open: true, fullscreen: false, maximized: false }
    }

    pub fn count(&self) -> usize {
        self.count
    }
    /// 目前選取的窗格。只有 debug 的 dump 與測試用得到，release 建置不需要。
    #[cfg(any(debug_assertions, test))]
    pub fn focus(&self) -> usize {
        self.focus
    }
    pub fn overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref()
    }
    pub fn size(&self) -> (f64, f64) {
        self.size
    }
    pub fn set_size(&mut self, size: (f64, f64)) {
        self.size = size;
    }

    pub fn bar_w(&self) -> f64 {
        if self.bar_open { layout::BAR_W_OPEN } else { layout::BAR_W }
    }

    pub fn toggle_sidebar(&mut self) -> Effects {
        self.bar_open = !self.bar_open;
        Effects { relayout: true, ..Default::default() }
    }

    pub fn set_maximized(&mut self, on: bool) {
        self.maximized = on;
    }

    /// 標題列目前佔的高度。
    pub fn title_h(&self) -> f64 {
        if self.fullscreen { 0.0 } else { layout::TITLE_H }
    }

    pub fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
    }

    /// 窗格裡網頁的矩形：全螢幕沒有網址列，整格都是網頁。
    fn page_rect(&self, pane: Rect) -> Rect {
        if self.fullscreen { pane } else { layout::page_rect(pane) }
    }

    /// 目前版面的窗格矩形。
    fn pane_rects(&self) -> Vec<Rect> {
        if self.fullscreen {
            // 把側邊欄的空間加回去。
            let mut rects = layout::pane_rects(self.size.0 + layout::BAR_W, self.size.1, self.count);
            rects.iter_mut().for_each(|r| r.x -= layout::BAR_W);
            return rects;
        }
        let extra = self.bar_w() - layout::BAR_W;
        let mut rects = layout::pane_rects(self.size.0 - extra, self.size.1 - layout::TITLE_H, self.count);
        rects.iter_mut().for_each(|r| r.y += layout::TITLE_H);
        rects.iter_mut().for_each(|r| r.x += extra);
        rects
    }
    #[cfg(test)]
    pub fn is_loaded(&self, bookmark_id: u32) -> bool {
        self.loaded.contains(&bookmark_id)
    }

    /// 頁面載入完成時回報網址。頁面已經被關掉的（晚到的回報）直接忽略。
    pub fn set_url(&mut self, bookmark_id: u32, url: String) {
        if self.loaded.contains(&bookmark_id) {
            self.urls.insert(bookmark_id, url);
        }
    }

    /// 這個 bookmark 在第幾格（背景或沒載入的是 None）。
    pub fn pane_of(&self, bookmark_id: u32) -> Option<usize> {
        self.panes[..self.count].iter().position(|p| *p == Some(bookmark_id))
    }

    /// 選取窗格上的 bookmark（空窗格回傳 None）。
    pub fn focused_bookmark(&self) -> Option<u32> {
        self.panes[self.focus]
    }

    /// 每個已建立的頁面該放在哪：不在窗格裡的是 None（要隱藏）。依 bookmark id 排序，結果固定。
    pub fn placements(&self) -> Vec<(u32, Option<Rect>)> {
        let rects = self.pane_rects();
        let mut ids: Vec<u32> = self.loaded.iter().copied().collect();
        ids.sort_unstable();
        ids.into_iter().map(|id| (id, self.pane_of(id).map(|i| self.page_rect(rects[i])))).collect()
    }

    // ---------- 彈出層的顯示／隱藏 ----------

    fn show(&mut self, o: Overlay) -> Effects {
        let was_hidden = self.overlay.is_none();
        self.overlay = Some(o);
        Effects { overlay_visible: was_hidden.then_some(true), ..Default::default() }
    }

    fn hide(&mut self) -> Effects {
        if self.overlay.take().is_none() {
            return Effects::default();
        }
        Effects { overlay_visible: Some(false), focus_page: true, ..Default::default() }
    }

    /// 面板開啟時才會有東西可改；沒開的時候（晚到的指令）一律忽略。
    fn panel(&mut self) -> Option<&mut Overlay> {
        self.overlay.as_mut()
    }

    /// 面板剛開、或切換分類時右側預設看哪一項：優先是選取窗格正在看的 bookmark（Profiles 分類則是它所屬的 profile），
    /// 沒有就是清單第一項，清單是空的就什麼都不選。
    fn initial_selection(&self, tab: Tab) -> Selected {
        let focused = self.focused_bookmark().and_then(|b| self.store.bookmark(b));
        let id = match tab {
            Tab::Bookmarks => focused.map(|b| b.id).or_else(|| self.store.data.bookmarks.first().map(|b| b.id)),
            Tab::Profiles => focused.map(|b| b.profile_id).or_else(|| self.store.data.profiles.first().map(|p| p.id)),
        };
        id.map_or(Selected::None, |id| Selected::Item { id })
    }

    /// 選取的項目是否還在（刪除之後用來決定要保留還是重選）。草稿一律保留。
    fn still_selectable(&self, tab: Tab, selected: Selected) -> bool {
        match (tab, selected) {
            (_, Selected::New { .. }) => true,
            (Tab::Bookmarks, Selected::Item { id }) => self.store.bookmark(id).is_some(),
            (Tab::Profiles, Selected::Item { id }) => self.store.profile(id).is_some(),
            (_, Selected::None) => false,
        }
    }

    /// 動作做完後更新面板：換到 `selected`（None 表示維持原本選的）、帶上錯誤訊息，並關掉確認框。
    fn settle(&mut self, tab: Tab, selected: Option<Selected>, error: Option<String>) {
        if let Some(o) = self.panel() {
            o.tab = tab;
            if let Some(s) = selected {
                o.selected = s;
            }
            o.error = error;
            o.notice = None;
            o.confirm = None;
        }
    }

    /// 刪除之後：還在的項目與草稿維持原樣，被刪掉的就退回預設的選取。
    fn settle_after_delete(&mut self, tab: Tab, error: Option<String>) {
        let current = self.overlay.as_ref().map(|o| o.selected);
        let keep = current.filter(|s| self.still_selectable(tab, *s));
        let selected = keep.unwrap_or_else(|| self.initial_selection(tab));
        self.settle(tab, Some(selected), error);
    }

    // ---------- 頁面的生命週期 ----------

    /// bookmark 要消失了：從窗格拿掉、忘記網址、標記頁面關閉。回傳真的有頁面要關的 id。
    fn forget(&mut self, ids: &[u32]) -> Vec<u32> {
        let mut removed = Vec::new();
        for id in ids {
            for slot in self.panes.iter_mut().filter(|s| **s == Some(*id)) {
                *slot = None;
            }
            self.urls.remove(id);
            if self.mcp_target == Some(*id) {
                self.mcp_target = None;
            }
            if self.loaded.remove(id) {
                removed.push(*id);
            }
        }
        removed
    }

    // ---------- MCP（AI 操作） ----------

    /// 會操作頁面的工具都先經過這裡：回傳目標 bookmark，沒有就是給 AI 看的錯誤訊息。
    pub fn mcp_target(&self) -> Result<u32, String> {
        self.mcp_target.ok_or_else(|| {
            "沒有目標頁面（還沒選，或原本的頁面已被關閉、刪除）。請用 browser_list_pages 查 bookmark_id，再用 browser_select_page 選擇。".to_string()
        })
    }

    /// 選 AI 的目標頁面，沒開過就建立。`pane`（從 0 起算）有值時把頁面放進那一格，原內容退到背景；
    /// 頁面原本在別格就搬過來、原格留空。跟 `open_bookmark` 不同：**不動使用者選取的窗格，也不搶鍵盤焦點**。
    /// 失敗時什麼都不改。
    pub fn select_page(&mut self, id: u32, pane: Option<usize>) -> Result<Effects, String> {
        if self.store.bookmark(id).is_none() {
            return Err(format!("找不到 bookmark_id {id}。請用 browser_list_pages 查詢。"));
        }
        if let Some(p) = pane.filter(|p| *p >= self.count) {
            return Err(format!("目前版面只有 {} 格，沒有第 {} 格。請先用 browser_set_layout 切換版面。", self.count, p + 1));
        }
        let mut relayout = false;
        if let Some(p) = pane.filter(|p| self.panes[*p] != Some(id)) {
            if let Some(old) = self.pane_of(id) {
                self.panes[old] = None;
            }
            self.panes[p] = Some(id);
            relayout = true;
        }
        let create = self.loaded.insert(id);
        self.mcp_target = Some(id);
        Ok(Effects { relayout, add_page: create.then_some(id), ..Default::default() })
    }

    /// 截圖與座標點擊要看得到頁面：目標在背景時放進窗格。
    /// 優先用空格，其次用使用者沒選取的最後一格；只有一格時就用那一格。做完不還原。
    pub fn reveal_target(&mut self) -> Result<Effects, String> {
        let id = self.mcp_target()?;
        if self.pane_of(id).is_some() {
            return Ok(Effects::default());
        }
        let pane = (0..self.count)
            .find(|i| self.panes[*i].is_none())
            .or_else(|| (0..self.count).rev().find(|i| *i != self.focus))
            .unwrap_or(0);
        self.select_page(id, Some(pane))
    }

    /// `browser_list_profiles` 的內容。不含瀏覽資料夾名稱。
    pub fn profile_list(&self) -> serde_json::Value {
        let list: Vec<_> = self
            .store
            .data
            .profiles
            .iter()
            .map(|p| serde_json::json!({ "profile_id": p.id, "name": p.name, "bookmark_count": self.store.bookmark_count(p.id) }))
            .collect();
        serde_json::json!(list)
    }

    /// `browser_list_pages` 的內容；`profile_id` 有值時只列那個 profile 的。
    /// `state` 是 `not_opened`、`background` 或 `pane N`（從 1 起算）。沒開過或還沒回報網址的頁面顯示 bookmark 存的網址。
    pub fn page_list(&self, profile_id: Option<u32>) -> Result<serde_json::Value, String> {
        if let Some(p) = profile_id.filter(|p| self.store.profile(*p).is_none()) {
            return Err(format!("找不到 profile_id {p}。請用 browser_list_profiles 查詢。"));
        }
        let list: Vec<_> = self
            .store
            .data
            .bookmarks
            .iter()
            .filter(|b| profile_id.map_or(true, |p| b.profile_id == p))
            .map(|b| {
                let state = match self.pane_of(b.id) {
                    Some(i) => format!("pane {}", i + 1),
                    None if self.loaded.contains(&b.id) => "background".to_string(),
                    None => "not_opened".to_string(),
                };
                serde_json::json!({
                    "bookmark_id": b.id,
                    "name": b.name,
                    "profile_id": b.profile_id,
                    "state": state,
                    "url": self.urls.get(&b.id).unwrap_or(&b.url),
                    "is_target": self.mcp_target == Some(b.id),
                })
            })
            .collect();
        Ok(serde_json::json!(list))
    }

    // ---------- 主介面送來的指令 ----------

    pub fn set_layout(&mut self, count: usize) -> Effects {
        if ![1, 2, 4].contains(&count) {
            return Effects::default();
        }
        // 縮小時，被拿掉的窗格裡的 bookmark 退到背景（頁面保留，只是隱藏）。
        for slot in &mut self.panes[count.min(MAX_PANES)..] {
            *slot = None;
        }
        self.count = count;
        self.focus = self.focus.min(count - 1);
        Effects { relayout: true, ..Default::default() }
    }

    pub fn focus_pane(&mut self, index: usize) -> Effects {
        if index >= self.count {
            return Effects::default();
        }
        self.focus = index;
        Effects { focus_page: true, ..Default::default() }
    }

    /// 點網址列：選取該窗格，但焦點留給主介面，不能交給頁面。
    pub fn focus_address(&mut self, index: usize) -> Effects {
        if self.overlay.is_some() || index >= self.count {
            return Effects::default();
        }
        self.focus = index;
        Effects { focus_shell: true, ..Default::default() }
    }

    /// 網址列按 Enter。網址規則同 `browser_navigate`；不合格就什麼都不做。
    /// - 窗格有頁面：原頁面前往新網址，仍屬於原本的 bookmark，存的網址不變。
    /// - 空窗格：頁面一定屬於某個 bookmark（決定用哪個 profile），所以只有「剛好一個」
    ///   bookmark 存的就是這個網址時，才把它開在這格；沒有或有多個都不做事。
    pub fn navigate_pane(&mut self, index: usize, raw: &str) -> Effects {
        if self.overlay.is_some() || index >= self.count {
            return Effects::default();
        }
        let Ok(url) = address::normalize(raw) else { return Effects::default() };
        if let Some(id) = self.panes[index] {
            self.focus = index;
            return Effects { load: Some((id, url)), focus_page: true, ..Default::default() };
        }
        let mut same = self.store.data.bookmarks.iter().filter(|b| address::normalize(&b.url).is_ok_and(|u| u == url));
        let (Some(id), None) = (same.next().map(|b| b.id), same.next()) else { return Effects::default() };
        self.focus = index;
        // 已經在背景或別格的頁面可能停在別的網址，要再導向一次；新建的頁面本來就載入這個網址。
        let was_loaded = self.loaded.contains(&id);
        let mut fx = self.open_bookmark(id);
        fx.load = was_loaded.then_some((id, url));
        fx.focus_page = true;
        fx
    }

    /// Ctrl+Tab（`back` 是 Ctrl+Shift+Tab）：依窗格順序循環選取，空窗格也算一格。
    /// 只有一格、或設定面板開著時不做事。
    pub fn cycle_pane(&mut self, back: bool) -> Effects {
        if self.overlay.is_some() || self.count < 2 {
            return Effects::default();
        }
        let step = if back { self.count - 1 } else { 1 };
        self.focus_pane((self.focus + step) % self.count)
    }

    /// Ctrl+方向鍵：移動選取的窗格或分割版面，規則見 `layout::move_selected`。
    /// 設定面板開著、或往邊界推時不做事。
    pub fn move_pane(&mut self, dir: Direction) -> Effects {
        if self.overlay.is_some() {
            return Effects::default();
        }
        let Some((count, focus, panes)) = layout::move_selected(self.count, self.focus, self.panes, dir) else {
            return Effects::default();
        };
        (self.count, self.focus, self.panes) = (count, focus, panes);
        Effects { relayout: true, focus_page: true, ..Default::default() }
    }

    /// 使用者點進某個頁面，頁面取得焦點。回傳選取窗格是否有變。
    pub fn focus_bookmark(&mut self, bookmark_id: u32) -> bool {
        match self.pane_of(bookmark_id) {
            Some(i) if i != self.focus => {
                self.focus = i;
                true
            }
            _ => false,
        }
    }

    /// 點左側 bar 的 bookmark：
    /// 一律放進選取的窗格，原本在那格的 bookmark 退到背景。
    /// - 已經在別的窗格：搬過來（不交換），原窗格變空白；頁面不重新載入。
    /// - 已經在選取的窗格：只把焦點給頁面。
    /// - 還沒載入的此時才建立頁面。
    pub fn open_bookmark(&mut self, id: u32) -> Effects {
        if self.store.bookmark(id).is_none() {
            return Effects::default();
        }
        match self.pane_of(id) {
            Some(i) if i == self.focus => return Effects { focus_page: true, ..Default::default() },
            Some(i) => self.panes[i] = None,
            None => {}
        }
        self.panes[self.focus] = Some(id);
        let create = self.loaded.insert(id);
        Effects { relayout: true, add_page: create.then_some(id), focus_page: true, ..Default::default() }
    }

    /// 右鍵點左側的 bookmark：關閉它的頁面，所在窗格變空白。bookmark 與登入資料都保留。
    pub fn close_bookmark(&mut self, id: u32) -> Effects {
        let removed = self.forget(&[id]);
        Effects { relayout: !removed.is_empty(), remove_pages: removed, ..Default::default() }
    }

    /// Ctrl+W 要關的 bookmark：選取窗格上的那個。空窗格、或設定面板開著時沒有。
    pub fn bookmark_to_close(&self) -> Option<u32> {
        if self.overlay.is_some() {
            return None;
        }
        self.focused_bookmark()
    }

    /// 左側 ⚙：開設定面板，停在某個分類，右側預設看 `initial_selection`。
    /// 面板開著時切換分類、按草稿的「取消」也是送這個（回到預設選取）。
    pub fn open_manage(&mut self, tab: Tab) -> Effects {
        let selected = self.initial_selection(tab);
        self.show(Overlay { tab, selected, error: None, notice: None, busy: false, confirm: None })
    }

    // ---------- 彈出層送來的指令 ----------

    /// 右側換成這個分類的項目（錯誤訊息與確認框一併清掉）。
    fn select(&mut self, tab: Tab, selected: Selected) -> Effects {
        self.settle(tab, Some(selected), None);
        Effects::default()
    }

    /// 右側換成「新增 bookmark」的空白草稿。
    pub fn open_add_bookmark(&mut self) -> Effects {
        // 預設選目前窗格的 bookmark 所屬的 profile；空窗格就用第一個 profile。
        let profile_id = self
            .focused_bookmark()
            .and_then(|b| self.store.bookmark(b))
            .map(|b| b.profile_id)
            .or_else(|| self.store.data.profiles.first().map(|p| p.id));
        self.select(Tab::Bookmarks, Selected::New { profile_id })
    }

    /// 右側換成「新增 profile」的空白草稿。
    pub fn open_add_profile(&mut self) -> Effects {
        self.select(Tab::Profiles, Selected::New { profile_id: None })
    }

    /// 右側換成這個 bookmark 的詳細資料。
    pub fn open_edit_bookmark(&mut self, id: u32) -> Effects {
        if self.store.bookmark(id).is_none() {
            return Effects::default();
        }
        self.select(Tab::Bookmarks, Selected::Item { id })
    }

    /// 右側換成這個 profile 的詳細資料。
    pub fn open_edit_profile(&mut self, id: u32) -> Effects {
        if self.store.profile(id).is_none() {
            return Effects::default();
        }
        self.select(Tab::Profiles, Selected::Item { id })
    }

    /// 疊上刪除確認框；面板沒開的時候忽略。
    fn ask(&mut self, confirm: Confirm) -> Effects {
        if let Some(o) = self.panel() {
            o.error = None;
            o.confirm = Some(confirm);
        }
        Effects::default()
    }

    pub fn ask_delete_bookmark(&mut self, id: u32) -> Effects {
        let Some(b) = self.store.bookmark(id) else { return Effects::default() };
        let message = format!("將刪除 bookmark「{}」", b.name);
        self.ask(Confirm { title: "刪除 bookmark".into(), message, pending: Pending::DeleteBookmark { id } })
    }

    pub fn ask_delete_profile(&mut self, id: u32) -> Effects {
        let Some(p) = self.store.profile(id) else { return Effects::default() };
        let message = format!("將刪除 profile「{}」，並連同底下 {} 個 bookmark 一併刪除。登入狀態等瀏覽資料也會刪除，無法復原", p.name, self.store.bookmark_count(id));
        self.ask(Confirm { title: "刪除 profile".into(), message, pending: Pending::DeleteProfile { id } })
    }

    /// 驗證失敗時停在原本的項目，錯誤訊息顯示在詳細資料區（輸入的值留在前端，不會被洗掉）；成功就選到剛存好的那一項。
    /// 修改已載入的 bookmark：換了 profile 要重建頁面（瀏覽資料建好後不能換）；只換網址就導向新網址。
    pub fn save_bookmark(&mut self, id: Option<u32>, name: String, url: String, profile_id: Option<u32>, alias: Option<String>) -> Effects {
        let old = id.and_then(|i| self.store.bookmark(i).cloned());
        match self.store.save_bookmark(id, &name, &url, profile_id, alias.as_deref()) {
            Ok(saved) => {
                let mut fx = Effects::default();
                let new = self.store.bookmark(saved).cloned();
                if let (Some(old), Some(new)) = (old, new) {
                    if self.loaded.contains(&saved) {
                        if old.profile_id != new.profile_id {
                            self.urls.remove(&saved);
                            fx.remove_pages = vec![saved];
                            fx.add_page = Some(saved);
                            fx.relayout = true;
                        } else if old.url != new.url {
                            fx.load = Some((saved, new.url));
                        }
                    }
                }
                self.settle(Tab::Bookmarks, Some(Selected::Item { id: saved }), None);
                fx
            }
            Err(e) => {
                self.settle(Tab::Bookmarks, None, Some(e));
                Effects::default()
            }
        }
    }

    /// 側邊欄排序。清單不合格或寫入失敗時順序不變；之後推送的狀態會讓前端回到原順序。
    pub fn reorder_bookmarks(&mut self, ids: &[u32]) -> Effects {
        if let Err(e) = self.store.reorder_bookmarks(ids) {
            eprintln!("[workspace] 無法排序 bookmark: {e}");
        }
        Effects::default()
    }

    pub fn add_profile(&mut self, name: &str) -> Effects {
        // profile 只是一組瀏覽資料，沒有頁面：第一次有 bookmark 用到它時才會建立資料夾。
        match self.store.add_profile(name) {
            Ok(id) => self.settle(Tab::Profiles, Some(Selected::Item { id }), None),
            Err(e) => self.settle(Tab::Profiles, None, Some(e)),
        }
        Effects::default()
    }

    pub fn rename_profile(&mut self, id: u32, name: &str) -> Effects {
        match self.store.rename_profile(id, name) {
            Ok(()) => self.settle(Tab::Profiles, Some(Selected::Item { id }), None),
            Err(e) => self.settle(Tab::Profiles, None, Some(e)),
        }
        Effects::default()
    }

    pub fn confirm(&mut self) -> Effects {
        let Some(pending) = self.overlay.as_ref().and_then(|o| o.confirm.as_ref()).map(|c| c.pending.clone()) else {
            return Effects::default();
        };
        match pending {
            Pending::DeleteBookmark { id } => {
                let _ = self.store.delete_bookmark(id);
                let removed = self.forget(&[id]);
                self.settle_after_delete(Tab::Bookmarks, None);
                Effects { relayout: !removed.is_empty(), remove_pages: removed, ..Default::default() }
            }
            Pending::DeleteProfile { id } => {
                let doomed: Vec<u32> = self.store.data.bookmarks.iter().filter(|b| b.profile_id == id).map(|b| b.id).collect();
                let data_dir = self.store.profile(id).map(|p| p.data_dir.clone()).unwrap_or_default();
                match self.store.delete_profile(id) {
                    Ok(_) => {
                        let removed = self.forget(&doomed);
                        self.settle_after_delete(Tab::Profiles, None);
                        Effects { relayout: !removed.is_empty(), remove_pages: removed, remove_profile: Some((id, data_dir)), ..Default::default() }
                    }
                    Err(e) => {
                        self.settle_after_delete(Tab::Profiles, Some(e));
                        Effects::default()
                    }
                }
            }
        }
    }

    /// 取消／Esc：有確認框就先關確認框，設定面板本身才真的關閉。
    pub fn close_overlay(&mut self) -> Effects {
        if let Some(o) = self.panel() {
            if o.confirm.take().is_some() {
                return Effects::default();
            }
        }
        self.hide()
    }

    // ---------- 匯出／匯入 ----------

    pub fn transfer_progress(&mut self, message: String) {
        if let Some(o) = self.panel() {
            o.busy = true;
            o.error = None;
            o.notice = Some(message);
        }
    }

    /// 結束：選到 `profile_id`，顯示成功或失敗訊息。
    pub fn transfer_done(&mut self, profile_id: Option<u32>, result: Result<String, String>) {
        let selected = profile_id.map(|id| Selected::Item { id });
        let (notice, error) = match result {
            Ok(m) => (Some(m), None),
            Err(e) => (None, Some(e)),
        };
        self.settle(Tab::Profiles, selected, error);
        if let Some(o) = self.panel() {
            o.notice = notice;
            o.busy = false;
        }
    }

    /// 目前開著的頁面所在的網址（屬於這個 profile 的）。
    pub fn page_urls(&self, profile_id: u32) -> Vec<&str> {
        self.urls
            .iter()
            .filter(|(id, _)| self.store.bookmark(**id).is_some_and(|b| b.profile_id == profile_id))
            .map(|(_, u)| u.as_str())
            .collect()
    }

    // ---------- 推給前端的完整狀態 ----------

    pub fn snapshot(&self) -> serde_json::Value {
        let rects = self.pane_rects();
        let panes: Vec<PaneInfo> = rects
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let bid = self.panes[i];
                // 頁面還沒回報網址前，先顯示 bookmark 自己的網址。
                let url = bid
                    .and_then(|b| self.urls.get(&b).cloned().or_else(|| self.store.bookmark(b).map(|bm| bm.url.clone())))
                    .unwrap_or_default();
                PaneInfo { index: i, bookmark_id: bid, x: r.x, y: r.y, w: r.w, h: r.h, url }
            })
            .collect();
        let mut loaded: Vec<u32> = self.loaded.iter().copied().collect();
        loaded.sort_unstable();
        serde_json::json!({
            "loaded": loaded,
            "profiles": self.store.data.profiles,
            "bookmarks": self.store.data.bookmarks,
            "layout": {
                "count": self.count, "focus": self.focus,
                "width": self.size.0, "height": self.size.1,
                "bar_w": self.bar_w(), "bar_expanded": self.bar_open, "fullscreen": self.fullscreen, "url_h": layout::URL_H,
                "title_h": self.title_h(), "maximized": self.maximized,
                "panes": panes,
            },
            "overlay": self.overlay,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::{Data, Profile};

    const SIZE: (f64, f64) = (1100.0, 700.0);
    const MAIL: u32 = 11;
    const DOCS: u32 = 12;
    const VIDEO: u32 = 13;
    const CART: u32 = 14;

    /// 4 個 profile（id 1..4）：Work 有 Mail 與 Docs、Personal 有 Video、Shop 有 Cart、Test 沒有 bookmark。
    fn ws() -> Workspace {
        let mut store = Store::in_memory(Data { next_id: 10, ..Data::default() });
        store.data.profiles = ["Work", "Personal", "Test", "Shop"]
            .iter()
            .enumerate()
            .map(|(i, n)| Profile::new(i as u32 + 1, n.to_string()))
            .collect();
        store.save_bookmark(None, "Mail", "https://mail.example.com", Some(1), None).unwrap(); // 11
        store.save_bookmark(None, "Docs", "https://docs.example.com", Some(1), None).unwrap(); // 12
        store.save_bookmark(None, "Video", "https://video.example.com", Some(2), None).unwrap(); // 13
        store.save_bookmark(None, "Cart", "https://cart.example.com", Some(4), None).unwrap(); // 14
        let mut w = Workspace::new(store, SIZE);
        w.set_layout(2);
        w.toggle_sidebar();
        w
    }

    fn placed(w: &Workspace) -> Vec<u32> {
        w.placements().into_iter().filter(|(_, r)| r.is_some()).map(|(id, _)| id).collect()
    }

    fn only_overlay_shown() -> Effects {
        Effects { overlay_visible: Some(true), ..Default::default() }
    }

    fn pane_bookmarks(w: &Workspace) -> Vec<Option<u64>> {
        let s = w.snapshot();
        s["layout"]["panes"].as_array().unwrap().iter().map(|p| p["bookmark_id"].as_u64()).collect()
    }

    // ---- 初始狀態與版面 ----

    #[test]
    fn reorder_changes_snapshot_order_but_not_panes_and_ignores_bad_lists() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let ids = |w: &Workspace| w.snapshot()["bookmarks"].as_array().unwrap().iter().map(|b| b["id"].as_u64().unwrap()).collect::<Vec<_>>();
        let panes = pane_bookmarks(&w);
        assert_eq!(w.reorder_bookmarks(&[14, 13, 12, 11]), Effects::default());
        assert_eq!(ids(&w), [14, 13, 12, 11]);
        assert_eq!(pane_bookmarks(&w), panes);
        w.reorder_bookmarks(&[11, 12]);
        assert_eq!(ids(&w), [14, 13, 12, 11]);
    }

    #[test]
    fn starts_with_empty_panes_and_no_pages() {
        let w = ws();
        assert_eq!(pane_bookmarks(&w), [None, None]);
        assert!(w.placements().is_empty());
        assert_eq!(w.focused_bookmark(), None);
    }

    #[test]
    fn starts_with_one_pane_and_open_sidebar_however_many_bookmarks() {
        let mut store = Store::in_memory(Data::default());
        store.add_profile("Only").unwrap();
        let p = store.data.profiles[0].id;
        for name in ["A", "B", "C"] {
            store.save_bookmark(None, name, "https://a.example.com", Some(p), None).unwrap();
        }
        for store in [Store::in_memory(Data::default()), store] {
            let w = Workspace::new(store, SIZE);
            assert_eq!((w.count(), w.focus(), w.bar_w()), (1, 0, layout::BAR_W_OPEN));
            assert_eq!(w.snapshot()["layout"]["bar_expanded"], true);
        }
    }

    #[test]
    fn panes_sit_below_the_titlebar_except_in_fullscreen() {
        let mut w = ws();
        for r in w.pane_rects() {
            assert!(r.y >= layout::TITLE_H && r.y + r.h <= SIZE.1 + 0.001);
        }
        assert_eq!(w.snapshot()["layout"]["title_h"], layout::TITLE_H);
        w.set_fullscreen(true);
        assert_eq!(w.pane_rects()[0].y, 0.0);
        assert_eq!(w.snapshot()["layout"]["title_h"], 0.0);
    }

    #[test]
    fn toggle_sidebar_moves_panes_and_back() {
        let mut w = ws();
        let before = w.snapshot();
        assert_eq!(w.toggle_sidebar(), Effects { relayout: true, ..Default::default() });
        assert_eq!(w.snapshot()["layout"]["panes"][0]["x"], layout::BAR_W_OPEN);
        w.toggle_sidebar();
        assert_eq!(w.snapshot(), before);
    }

    #[test]
    fn fullscreen_leaves_only_the_pages() {
        let mut w = ws();
        w.toggle_sidebar();
        let before = w.snapshot();
        w.set_fullscreen(true);
        let rects = w.pane_rects();
        assert_eq!((rects[0].x, rects[0].y), (0.0, 0.0));
        let last = rects[rects.len() - 1];
        assert_eq!((last.x + last.w, last.y + last.h), w.size());
        assert_eq!(w.page_rect(rects[0]), rects[0]);
        w.set_fullscreen(false);
        assert_eq!(w.snapshot(), before);
    }

    #[test]
    fn set_layout_accepts_only_1_2_4() {
        let mut w = ws();
        assert_eq!(w.set_layout(4), Effects { relayout: true, ..Default::default() });
        assert_eq!(w.count(), 4);
        assert_eq!(w.set_layout(3), Effects::default());
        assert_eq!(w.set_layout(0), Effects::default());
        assert_eq!(w.count(), 4);
    }

    #[test]
    fn shrinking_layout_clamps_focus() {
        let mut w = ws();
        w.set_layout(4);
        w.focus_pane(3);
        w.set_layout(1);
        assert_eq!(w.focus(), 0);
    }

    #[test]
    fn shrinking_layout_sends_removed_panes_to_background_but_keeps_their_pages() {
        let mut w = ws();
        w.set_layout(4);
        for (pane, id) in [(0, MAIL), (1, DOCS), (2, VIDEO), (3, CART)] {
            w.focus_pane(pane);
            w.open_bookmark(id);
        }
        w.set_layout(2);
        assert_eq!(placed(&w), [MAIL, DOCS]);
        assert!(w.is_loaded(VIDEO) && w.is_loaded(CART));
        assert_eq!(w.pane_of(VIDEO), None);
    }

    #[test]
    fn growing_layout_adds_empty_panes() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.set_layout(4);
        assert_eq!(pane_bookmarks(&w), [Some(MAIL as u64), None, None, None]);
    }

    #[test]
    fn focus_address_selects_the_pane_and_keeps_focus_in_the_shell() {
        let mut w = ws();
        assert_eq!(w.focus_address(1), Effects { focus_shell: true, ..Default::default() });
        assert_eq!(w.focus(), 1);
        assert_eq!(w.focus_address(2), Effects::default());
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.focus_address(0), Effects::default());
    }

    #[test]
    fn navigate_pane_loads_in_the_existing_page_and_keeps_the_bookmark() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let fx = w.navigate_pane(0, "other.example.org/a");
        assert_eq!(fx, Effects { load: Some((MAIL, "https://other.example.org/a".into())), focus_page: true, ..Default::default() });
        assert_eq!(pane_bookmarks(&w)[0], Some(u64::from(MAIL)));
        assert_eq!(w.store.bookmark(MAIL).unwrap().url, "https://mail.example.com");
        for bad in ["", "javascript:alert(1)", "file:///etc/passwd", "a b"] {
            assert_eq!(w.navigate_pane(0, bad), Effects::default(), "{bad}");
        }
        assert_eq!(w.navigate_pane(9, "a.com"), Effects::default());
    }

    #[test]
    fn navigate_empty_pane_only_opens_a_single_matching_bookmark() {
        let mut w = ws();
        assert_eq!(w.navigate_pane(1, "unknown.example.com"), Effects::default());
        assert_eq!(w.focus(), 0);
        let fx = w.navigate_pane(1, "docs.example.com");
        assert_eq!((fx.add_page, fx.load, fx.focus_page), (Some(12), None, true));
        assert_eq!(pane_bookmarks(&w)[1], Some(12));

        // 已在背景的頁面：放回窗格並導回輸入的網址。
        w.set_layout(1);
        w.set_layout(2);
        let fx = w.navigate_pane(1, "docs.example.com");
        assert_eq!(fx.load, Some((12, "https://docs.example.com/".into())));
        assert_eq!(fx.add_page, None);

        // 同網址有兩個 bookmark（profile 不同）時不猜。
        w.store.save_bookmark(None, "Cart2", "https://cart.example.com", Some(1), None).unwrap();
        w.set_layout(1);
        w.set_layout(2);
        assert_eq!(w.navigate_pane(1, "cart.example.com"), Effects::default());
    }

    #[test]
    fn cycle_pane_wraps_both_ways_including_empty_panes() {
        let mut w = ws();
        w.set_layout(4);
        for expected in [1, 2, 3, 0] {
            assert!(w.cycle_pane(false).focus_page);
            assert_eq!(w.focus(), expected);
        }
        for expected in [3, 2, 1, 0] {
            w.cycle_pane(true);
            assert_eq!(w.focus(), expected);
        }
    }

    #[test]
    fn cycle_pane_does_nothing_with_one_pane_or_open_panel() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.cycle_pane(false), Effects::default());
        w.close_overlay();
        w.set_layout(1);
        assert_eq!(w.cycle_pane(false), Effects::default());
        assert_eq!(w.focus(), 0);
    }

    #[test]
    fn move_pane_splits_and_swaps_without_reloading_pages() {
        let mut w = ws();
        w.set_layout(1);
        w.open_bookmark(MAIL);
        let moved = Effects { relayout: true, focus_page: true, ..Default::default() };
        assert_eq!(w.move_pane(Direction::Right), moved);
        assert_eq!(pane_bookmarks(&w), [None, Some(MAIL as u64)]);
        w.focus_pane(0);
        w.open_bookmark(DOCS);
        assert_eq!(w.move_pane(Direction::Down), moved);
        assert_eq!(pane_bookmarks(&w), [None, None, Some(DOCS as u64), Some(MAIL as u64)]);
        assert_eq!((w.count(), w.focus()), (4, 2));
        assert_eq!(w.move_pane(Direction::Left), Effects::default());
        assert_eq!(w.move_pane(Direction::Right), moved);
        assert_eq!(w.focused_bookmark(), Some(DOCS));
        assert!(w.is_loaded(MAIL) && w.is_loaded(DOCS));
        assert_eq!(placed(&w), [MAIL, DOCS]);
        // 4 格下列往下回到 1 格：選取的 DOCS 成為唯一窗格，MAIL 退到背景但頁面保留。
        assert_eq!(w.move_pane(Direction::Down), moved);
        assert_eq!((w.count(), w.focus(), w.focused_bookmark()), (1, 0, Some(DOCS)));
        assert_eq!(placed(&w), [DOCS]);
        assert!(w.is_loaded(MAIL) && w.pane_of(MAIL).is_none());
    }

    #[test]
    fn move_pane_does_nothing_while_a_panel_is_open() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.move_pane(Direction::Right), Effects::default());
        assert_eq!((w.count(), w.focus()), (2, 0));
    }

    #[test]
    fn focus_pane_ignores_out_of_range_index() {
        let mut w = ws();
        assert!(w.focus_pane(1).focus_page);
        assert_eq!(w.focus_pane(2), Effects::default());
        assert_eq!(w.focus(), 1);
    }

    // ---- 開啟 bookmark ----

    #[test]
    fn first_click_creates_the_page_in_the_selected_pane() {
        let mut w = ws();
        let fx = w.open_bookmark(MAIL);
        assert_eq!(fx, Effects { relayout: true, add_page: Some(MAIL), focus_page: true, ..Default::default() });
        assert_eq!(w.pane_of(MAIL), Some(0));
        assert_eq!(placed(&w), [MAIL]);
    }

    #[test]
    fn page_goes_to_whichever_pane_is_selected() {
        let mut w = ws();
        w.focus_pane(1);
        w.open_bookmark(VIDEO);
        assert_eq!(pane_bookmarks(&w), [None, Some(VIDEO as u64)]);
        let rects = w.placements();
        assert!(rects[0].1.unwrap().x > layout::BAR_W + 400.0, "第 2 格在右半邊");
    }

    #[test]
    fn a_bookmark_never_needs_its_profile_to_be_visible_or_unique() {
        // 同一個 profile 的兩個 bookmark 可以同時顯示在兩格。
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.focus_pane(1);
        w.open_bookmark(DOCS);
        assert_eq!(placed(&w), [MAIL, DOCS]);
    }

    #[test]
    fn opening_a_background_bookmark_replaces_the_selected_pane_and_keeps_the_old_page() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let fx = w.open_bookmark(DOCS);
        assert_eq!(fx.add_page, Some(DOCS));
        assert_eq!(placed(&w), [DOCS]);
        assert!(w.is_loaded(MAIL), "被換掉的頁面留在背景");
        assert_eq!(w.pane_of(MAIL), None);
    }

    #[test]
    fn reopening_a_background_bookmark_reuses_its_page() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.open_bookmark(DOCS);
        let fx = w.open_bookmark(MAIL);
        assert_eq!(fx, Effects { relayout: true, focus_page: true, ..Default::default() });
        assert_eq!(placed(&w), [MAIL]);
        assert!(w.is_loaded(DOCS));
    }

    #[test]
    fn opening_a_bookmark_from_another_pane_moves_it_to_the_selected_pane() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.focus_pane(1);
        w.open_bookmark(DOCS);
        w.focus_pane(0);
        let fx = w.open_bookmark(DOCS);
        assert_eq!(fx, Effects { relayout: true, focus_page: true, ..Default::default() });
        assert_eq!(w.focus(), 0);
        assert_eq!(pane_bookmarks(&w), [Some(DOCS as u64), None], "不交換，原窗格變空白");
        assert!(w.is_loaded(MAIL), "原本在選取窗格的頁面退到背景");
        assert_eq!(w.snapshot()["loaded"], serde_json::json!([MAIL, DOCS]));
    }

    #[test]
    fn a_bookmark_is_never_in_two_panes() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.focus_pane(1);
        w.open_bookmark(MAIL);
        assert_eq!(w.focus(), 1);
        assert_eq!(pane_bookmarks(&w), [None, Some(MAIL as u64)]);
    }

    #[test]
    fn opening_an_unknown_bookmark_does_nothing() {
        let mut w = ws();
        assert_eq!(w.open_bookmark(999), Effects::default());
        assert!(w.placements().is_empty());
    }

    #[test]
    fn page_focus_selects_its_pane_only_when_visible() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.focus_pane(1);
        w.open_bookmark(DOCS);
        assert!(w.focus_bookmark(MAIL));
        assert_eq!(w.focus(), 0);
        assert!(!w.focus_bookmark(MAIL), "已經是選取窗格就不算變動");
        w.open_bookmark(VIDEO); // 取代第 1 格的 Mail，Mail 退到背景
        assert!(!w.focus_bookmark(MAIL), "背景的頁面不會改變選取窗格");
        assert!(!w.focus_bookmark(999));
    }

    #[test]
    fn resize_changes_placements() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let before = w.placements()[0].1.unwrap();
        w.set_size((1400.0, 900.0));
        assert!(w.placements()[0].1.unwrap().w > before.w);
    }

    #[test]
    fn late_url_report_for_a_closed_page_is_ignored() {
        let mut w = ws();
        w.set_url(MAIL, "https://x.example.com/".into());
        w.open_bookmark(MAIL);
        assert_eq!(w.snapshot()["layout"]["panes"][0]["url"], "https://mail.example.com");
    }

    // ---- 設定面板 ----

    fn panel(w: &Workspace) -> &Overlay {
        w.overlay().expect("設定面板沒開")
    }

    fn item(id: u32) -> Selected {
        Selected::Item { id }
    }

    #[test]
    fn settings_opens_once_and_switching_tabs_does_not_toggle_visibility() {
        let mut w = ws();
        assert_eq!(w.open_manage(Tab::Bookmarks), only_overlay_shown());
        assert_eq!(w.open_manage(Tab::Profiles), Effects::default());
        assert_eq!(panel(&w).tab, Tab::Profiles);
    }

    #[test]
    fn opening_selects_the_first_item_when_no_pane_shows_anything() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(*panel(&w), Overlay { tab: Tab::Bookmarks, selected: item(MAIL), error: None, notice: None, busy: false, confirm: None });
        w.open_manage(Tab::Profiles);
        assert_eq!(panel(&w).selected, item(1));
    }

    #[test]
    fn opening_selects_what_the_selected_pane_is_showing() {
        let mut w = ws();
        w.open_bookmark(VIDEO);
        w.open_manage(Tab::Bookmarks);
        assert_eq!(panel(&w).selected, item(VIDEO));
        w.open_manage(Tab::Profiles);
        assert_eq!(panel(&w).selected, item(2), "Video 屬於 Personal（id 2）");
    }

    #[test]
    fn empty_lists_select_nothing() {
        let mut w = Workspace::new(Store::in_memory(Data::default()), SIZE);
        w.open_manage(Tab::Bookmarks);
        assert_eq!(panel(&w).selected, Selected::None);
        w.open_manage(Tab::Profiles);
        assert_eq!(panel(&w).selected, Selected::None);
    }

    #[test]
    fn closing_settings_hides_it_and_returns_focus_to_the_page() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.close_overlay(), Effects { overlay_visible: Some(false), focus_page: true, ..Default::default() });
        assert!(w.overlay().is_none());
    }

    #[test]
    fn close_without_overlay_is_a_no_op() {
        assert_eq!(ws().close_overlay(), Effects::default());
    }

    #[test]
    fn panel_commands_that_arrive_while_it_is_closed_are_ignored() {
        let mut w = ws();
        assert_eq!(w.open_add_bookmark(), Effects::default());
        assert_eq!(w.open_add_profile(), Effects::default());
        assert_eq!(w.open_edit_bookmark(MAIL), Effects::default());
        assert_eq!(w.open_edit_profile(1), Effects::default());
        assert_eq!(w.ask_delete_bookmark(MAIL), Effects::default());
        assert_eq!(w.ask_delete_profile(1), Effects::default());
        assert!(w.overlay().is_none(), "晚到的指令不會把面板叫出來");
    }

    #[test]
    fn selecting_an_item_shows_it_and_ignores_unknown_ids() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.open_edit_bookmark(VIDEO), Effects::default());
        assert_eq!(panel(&w).selected, item(VIDEO));
        w.open_edit_bookmark(999);
        assert_eq!(panel(&w).selected, item(VIDEO), "不存在的 id 不改變選取");
        w.open_edit_profile(3);
        assert_eq!((panel(&w).tab, panel(&w).selected), (Tab::Profiles, item(3)));
        w.open_edit_profile(999);
        assert_eq!(panel(&w).selected, item(3));
    }

    #[test]
    fn selecting_clears_the_error() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.add_profile("work");
        assert!(panel(&w).error.is_some());
        w.open_edit_profile(2);
        assert_eq!(panel(&w).error, None);
    }

    #[test]
    fn cancelling_a_draft_is_reopening_the_tab() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        assert!(matches!(panel(&w).selected, Selected::New { .. }));
        assert_eq!(w.open_manage(Tab::Bookmarks), Effects::default());
        assert_eq!(panel(&w).selected, item(MAIL));
    }

    #[test]
    fn escape_closes_the_confirmation_first_and_keeps_the_selection() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.open_edit_profile(2);
        w.ask_delete_profile(1);
        assert!(panel(&w).confirm.is_some());
        assert_eq!(w.close_overlay(), Effects::default());
        assert_eq!(*panel(&w), Overlay { tab: Tab::Profiles, selected: item(2), error: None, notice: None, busy: false, confirm: None });
        assert!(w.store.profile(1).is_some(), "取消不會刪");
        assert_eq!(w.close_overlay().overlay_visible, Some(false), "第二次才真的關面板");
    }

    #[test]
    fn escape_on_a_draft_closes_the_panel() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        assert_eq!(w.close_overlay().overlay_visible, Some(false));
    }

    #[test]
    fn confirm_without_pending_action_does_nothing() {
        let mut w = ws();
        assert_eq!(w.confirm(), Effects::default());
        w.open_manage(Tab::Bookmarks);
        let before = panel(&w).clone();
        assert_eq!(w.confirm(), Effects::default());
        assert_eq!(*panel(&w), before);
    }

    // ---- 新增與編輯 bookmark ----

    #[test]
    fn new_bookmark_defaults_to_the_selected_panes_profile() {
        let mut w = ws();
        w.open_bookmark(VIDEO);
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        assert_eq!(panel(&w).selected, Selected::New { profile_id: Some(2) });
    }

    #[test]
    fn new_bookmark_defaults_to_first_profile_when_pane_is_empty() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        assert_eq!(panel(&w).selected, Selected::New { profile_id: Some(1) });
    }

    #[test]
    fn new_profile_draft_is_on_the_profiles_tab_and_has_no_default() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_profile();
        assert_eq!((panel(&w).tab, panel(&w).selected), (Tab::Profiles, Selected::New { profile_id: None }));
    }

    #[test]
    fn valid_save_of_a_new_bookmark_selects_it() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        let fx = w.save_bookmark(None, "News".into(), "https://news.example.com".into(), Some(3), None);
        assert_eq!(fx, Effects::default());
        let id = w.store.data.bookmarks.last().unwrap().id;
        assert_eq!(*panel(&w), Overlay { tab: Tab::Bookmarks, selected: item(id), error: None, notice: None, busy: false, confirm: None });
        assert_eq!(w.store.data.bookmarks.len(), 5);
        assert!(w.placements().is_empty(), "新增不會自動打開頁面");
    }

    #[test]
    fn invalid_save_of_a_new_bookmark_stays_on_the_draft_with_the_error() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        let fx = w.save_bookmark(None, "News".into(), "not a url".into(), Some(3), None);
        assert_eq!(fx, Effects::default());
        assert_eq!(panel(&w).selected, Selected::New { profile_id: Some(1) });
        assert!(panel(&w).error.is_some());
        assert_eq!(w.store.data.bookmarks.len(), 4);
    }

    #[test]
    fn invalid_edit_stays_on_the_item_and_changes_nothing() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_edit_bookmark(DOCS);
        w.save_bookmark(Some(DOCS), "mail".into(), "https://docs.example.com".into(), Some(1), None); // 同 profile 已有 Mail
        assert_eq!(panel(&w).selected, item(DOCS));
        assert!(panel(&w).error.as_deref().unwrap().contains("同名"));
        assert_eq!(w.store.bookmark(DOCS).unwrap().name, "Docs");
    }

    #[test]
    fn a_valid_edit_keeps_the_item_selected_and_clears_the_error() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_edit_bookmark(DOCS);
        w.save_bookmark(Some(DOCS), "Docs".into(), "oops".into(), Some(1), None);
        assert!(panel(&w).error.is_some());
        w.save_bookmark(Some(DOCS), "Papers".into(), "https://docs.example.com".into(), Some(1), None);
        assert_eq!(*panel(&w), Overlay { tab: Tab::Bookmarks, selected: item(DOCS), error: None, notice: None, busy: false, confirm: None });
        assert_eq!(w.store.bookmark(DOCS).unwrap().name, "Papers");
    }

    #[test]
    fn editing_name_of_a_loaded_bookmark_leaves_its_page_alone() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let fx = w.save_bookmark(Some(MAIL), "Inbox".into(), "https://mail.example.com".into(), Some(1), None);
        assert_eq!(fx, Effects::default());
    }

    #[test]
    fn editing_url_of_a_loaded_bookmark_navigates_its_page() {
        let mut w = with_mail_open();
        let fx = w.save_bookmark(Some(MAIL), "Mail".into(), "https://mail2.example.com".into(), Some(1), None);
        let (id, url) = fx.load.expect("已載入的頁面要導向新網址");
        assert_eq!(id, MAIL);
        assert!(url.starts_with("https://mail2.example.com"));
        assert!(fx.add_page.is_none() && fx.remove_pages.is_empty());
    }

    fn with_mail_open() -> Workspace {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w
    }

    #[test]
    fn editing_url_of_an_unloaded_bookmark_needs_no_page_work() {
        let mut w = ws();
        let fx = w.save_bookmark(Some(MAIL), "Mail".into(), "https://mail2.example.com".into(), Some(1), None);
        assert_eq!(fx, Effects::default());
    }

    #[test]
    fn moving_a_loaded_bookmark_to_another_profile_rebuilds_its_page_in_the_same_pane() {
        let mut w = with_mail_open();
        let fx = w.save_bookmark(Some(MAIL), "Mail".into(), "https://mail.example.com".into(), Some(2), None);
        assert_eq!(fx.remove_pages, [MAIL]);
        assert_eq!(fx.add_page, Some(MAIL));
        assert!(fx.relayout);
        assert_eq!(w.pane_of(MAIL), Some(0));
        assert!(w.is_loaded(MAIL));
    }

    // ---- 刪除 bookmark ----

    #[test]
    fn deleting_bookmark_needs_confirmation_and_names_it() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.ask_delete_bookmark(MAIL), Effects::default());
        let c = panel(&w).confirm.as_ref().expect("要先確認");
        assert!(c.message.contains("Mail"));
        assert_eq!(c.pending, Pending::DeleteBookmark { id: MAIL });
        assert!(w.store.bookmark(MAIL).is_some(), "確認前不會刪");
        let before = panel(&w).clone();
        assert_eq!(w.ask_delete_bookmark(999), Effects::default());
        assert_eq!(*panel(&w), before);
    }

    #[test]
    fn confirmed_delete_of_a_never_opened_bookmark_touches_no_pages_and_selects_the_next_one() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.ask_delete_bookmark(MAIL);
        assert_eq!(w.confirm(), Effects::default());
        assert!(w.store.bookmark(MAIL).is_none());
        assert_eq!(*panel(&w), Overlay { tab: Tab::Bookmarks, selected: item(DOCS), error: None, notice: None, busy: false, confirm: None });
    }

    #[test]
    fn deleting_another_item_keeps_the_current_selection() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_edit_bookmark(VIDEO);
        w.ask_delete_bookmark(CART);
        w.confirm();
        assert_eq!(panel(&w).selected, item(VIDEO));
    }

    #[test]
    fn deleting_while_drafting_keeps_the_draft() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        w.open_add_bookmark();
        w.ask_delete_bookmark(MAIL);
        w.confirm();
        assert!(matches!(panel(&w).selected, Selected::New { .. }));
        assert!(w.store.bookmark(MAIL).is_none());
    }

    #[test]
    fn deleting_the_last_item_selects_nothing() {
        let mut w = ws();
        w.open_manage(Tab::Bookmarks);
        for id in [MAIL, DOCS, VIDEO, CART] {
            w.ask_delete_bookmark(id);
            w.confirm();
        }
        assert_eq!(panel(&w).selected, Selected::None);
    }

    #[test]
    fn confirmed_delete_of_a_visible_bookmark_closes_its_page_and_empties_its_pane() {
        let mut w = with_mail_open();
        w.open_manage(Tab::Bookmarks);
        w.ask_delete_bookmark(MAIL);
        let fx = w.confirm();
        assert_eq!(fx, Effects { relayout: true, remove_pages: vec![MAIL], ..Default::default() });
        assert_eq!(pane_bookmarks(&w), [None, None]);
        assert!(!w.is_loaded(MAIL));
    }

    #[test]
    fn confirmed_delete_of_a_background_bookmark_closes_only_its_page() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.open_bookmark(DOCS);
        w.open_manage(Tab::Bookmarks);
        w.ask_delete_bookmark(MAIL);
        let fx = w.confirm();
        assert_eq!(fx.remove_pages, [MAIL]);
        assert_eq!(placed(&w), [DOCS]);
    }

    // ---- profile ----

    #[test]
    fn add_profile_selects_it_and_creates_no_page() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.open_add_profile();
        assert_eq!(w.add_profile("Fresh"), Effects::default());
        let id = w.store.data.profiles.last().unwrap().id;
        assert_eq!(*panel(&w), Overlay { tab: Tab::Profiles, selected: item(id), error: None, notice: None, busy: false, confirm: None });
        assert_eq!(w.store.data.profiles.len(), 5);
        assert!(w.placements().is_empty());
    }

    #[test]
    fn add_profile_error_stays_on_the_draft() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.open_add_profile();
        w.add_profile("work");
        assert_eq!((panel(&w).tab, panel(&w).selected), (Tab::Profiles, Selected::New { profile_id: None }));
        assert!(panel(&w).error.is_some());
        assert_eq!(w.store.data.profiles.len(), 4);
    }

    #[test]
    fn rename_profile_success_and_failure() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.rename_profile(1, "Office");
        assert_eq!(*panel(&w), Overlay { tab: Tab::Profiles, selected: item(1), error: None, notice: None, busy: false, confirm: None });
        assert_eq!(w.store.profile(1).unwrap().name, "Office");
        w.rename_profile(1, "personal");
        assert!(panel(&w).error.is_some());
        assert_eq!(panel(&w).selected, item(1));
        assert_eq!(w.store.profile(1).unwrap().name, "Office");
    }

    #[test]
    fn deleting_profile_reports_bookmark_count() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        w.ask_delete_profile(1);
        let c = panel(&w).confirm.as_ref().expect("要先確認");
        assert!(c.message.contains("Work") && c.message.contains('2'));
        assert_eq!(c.pending, Pending::DeleteProfile { id: 1 });
        assert_eq!(w.ask_delete_profile(999), Effects::default());
    }

    #[test]
    fn confirmed_profile_delete_closes_only_its_bookmarks_pages_and_keeps_the_layout() {
        let mut w = ws();
        w.open_bookmark(MAIL); // Work，第 1 格
        w.focus_pane(1);
        w.open_bookmark(VIDEO); // Personal，第 2 格
        w.open_bookmark(DOCS); // Work，取代第 2 格，Video 退背景
        w.open_manage(Tab::Profiles);
        assert_eq!(panel(&w).selected, item(1), "選取窗格是 Docs，所以預設看它的 profile Work");
        let dir = w.store.profile(1).unwrap().data_dir.clone();
        w.ask_delete_profile(1);
        let fx = w.confirm();
        assert_eq!(fx.remove_profile, Some((1, dir)));
        let mut removed = fx.remove_pages.clone();
        removed.sort_unstable();
        assert_eq!(removed, [MAIL, DOCS]);
        assert!(fx.relayout);
        assert_eq!(w.count(), 2, "刪除不改版面");
        assert_eq!(pane_bookmarks(&w), [None, None]);
        assert!(w.is_loaded(VIDEO), "別的 profile 的頁面不受影響");
        assert!(w.store.bookmark(MAIL).is_none() && w.store.bookmark(DOCS).is_none());
        assert_eq!(*panel(&w), Overlay { tab: Tab::Profiles, selected: item(2), error: None, notice: None, busy: false, confirm: None });
    }

    #[test]
    fn deleting_a_profile_whose_bookmarks_were_never_opened_removes_no_pages() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        let dir = w.store.profile(2).unwrap().data_dir.clone();
        w.ask_delete_profile(2);
        let fx = w.confirm();
        assert_eq!(fx, Effects { remove_profile: Some((2, dir)), ..Default::default() });
    }

    #[test]
    fn deleting_an_empty_profile_works() {
        let mut w = ws();
        w.open_manage(Tab::Profiles);
        let dir = w.store.profile(3).unwrap().data_dir.clone();
        w.ask_delete_profile(3);
        assert_eq!(w.confirm(), Effects { remove_profile: Some((3, dir)), ..Default::default() });
        assert!(w.store.profile(3).is_none());
    }

    // ---- 推給前端的狀態 ----

    #[test]
    fn closing_a_bookmark_removes_its_page_and_it_can_be_reopened() {
        let mut s = Store::in_memory(Data { next_id: 10, profiles: vec![crate::domain::models::Profile::new(1, "Work")], bookmarks: vec![] });
        let id = s.save_bookmark(None, "Mail", "https://m.example/", Some(1), None).unwrap();
        let mut w = Workspace::new(s, (1100.0, 700.0));
        w.open_bookmark(id);
        let fx = w.close_bookmark(id);
        assert_eq!(fx.remove_pages, vec![id]);
        assert!(fx.relayout && !w.is_loaded(id) && w.pane_of(id).is_none());
        assert_eq!(w.close_bookmark(id), Effects::default(), "沒開著的 bookmark 不做任何事");
        assert_eq!(w.open_bookmark(id).add_page, Some(id));
    }

    #[test]
    fn ctrl_w_closes_only_the_bookmark_in_the_focused_pane() {
        let mut w = ws();
        w.set_layout(2);
        assert_eq!(w.bookmark_to_close(), None, "空窗格沒有東西可關");
        w.open_bookmark(DOCS);
        w.open_bookmark(MAIL); // 同一格：DOCS 退到背景
        w.focus_pane(1);
        assert_eq!(w.bookmark_to_close(), None);
        w.focus_pane(0);
        assert_eq!(w.bookmark_to_close(), Some(MAIL));
        let fx = w.close_bookmark(MAIL);
        assert_eq!(fx.remove_pages, vec![MAIL]);
        assert!(w.is_loaded(DOCS), "背景頁面不受影響");
        assert_eq!(w.bookmark_to_close(), None, "再按一次不會換關背景頁面");
    }

    #[test]
    fn ctrl_w_does_nothing_while_the_panel_is_open() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.open_manage(Tab::Bookmarks);
        assert_eq!(w.bookmark_to_close(), None);
        w.close_overlay();
        assert_eq!(w.bookmark_to_close(), Some(MAIL));
    }

    #[test]
    fn overlay_serializes_with_the_shape_the_ui_expects() {
        let v = serde_json::to_value(Overlay { tab: Tab::Profiles, selected: item(3), error: None, notice: None, busy: false, confirm: None }).unwrap();
        assert_eq!(v, serde_json::json!({ "tab": "profiles", "selected": { "kind": "item", "id": 3 }, "error": null, "notice": null, "busy": false, "confirm": null }));
        assert_eq!(serde_json::to_value(Selected::None).unwrap(), serde_json::json!({ "kind": "none" }));
        assert_eq!(serde_json::to_value(Selected::New { profile_id: Some(2) }).unwrap(), serde_json::json!({ "kind": "new", "profile_id": 2 }));
        let v = serde_json::to_value(Overlay {
            tab: Tab::Bookmarks,
            selected: Selected::None,
            error: Some("e".into()),
            notice: None,
            busy: false,
            confirm: Some(Confirm { title: "t".into(), message: "m".into(), pending: Pending::DeleteBookmark { id: 3 } }),
        })
        .unwrap();
        assert_eq!(v["error"], "e");
        assert_eq!(v["confirm"], serde_json::json!({ "title": "t", "message": "m", "pending": { "what": "delete_bookmark", "id": 3 } }));
    }

    #[test]
    fn snapshot_contains_everything_the_ui_draws() {
        let mut w = ws();
        assert!(w.snapshot()["overlay"].is_null(), "面板沒開就是 null");
        w.open_bookmark(MAIL);
        w.set_url(MAIL, "https://mail.example.com/inbox".into());
        w.open_manage(Tab::Bookmarks);
        let s = w.snapshot();
        assert_eq!(s["profiles"].as_array().unwrap().len(), 4);
        assert_eq!(s["bookmarks"].as_array().unwrap().len(), 4);
        assert_eq!(s["layout"]["count"], 2);
        assert_eq!(s["layout"]["bar_w"], layout::BAR_W);
        assert_eq!(s["layout"]["panes"][0]["bookmark_id"], MAIL);
        assert_eq!(s["layout"]["panes"][0]["url"], "https://mail.example.com/inbox");
        assert!(s["layout"]["panes"][1]["bookmark_id"].is_null());
        assert_eq!(s["layout"]["panes"][1]["url"], "");
        assert_eq!(s["overlay"]["tab"], "bookmarks");
        assert_eq!(s["overlay"]["selected"], serde_json::json!({ "kind": "item", "id": MAIL }));
    }

    #[test]
    fn pane_shows_the_bookmarks_own_url_until_the_page_reports_one() {
        let mut w = ws();
        w.open_bookmark(DOCS);
        assert_eq!(w.snapshot()["layout"]["panes"][0]["url"], "https://docs.example.com");
    }

    #[test]
    fn navigating_inside_a_page_does_not_change_which_bookmark_the_pane_holds() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.set_url(MAIL, "https://elsewhere.example.org/page".into());
        let s = w.snapshot();
        assert_eq!(s["layout"]["panes"][0]["bookmark_id"], MAIL);
        assert_eq!(s["layout"]["panes"][0]["url"], "https://elsewhere.example.org/page");
        assert_eq!(w.store.bookmark(MAIL).unwrap().url, "https://mail.example.com", "bookmark 存的網址（首頁）不變");
    }

    // ---- MCP：目標頁面 ----

    #[test]
    fn select_page_without_pane_opens_it_in_the_background() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let fx = w.select_page(DOCS, None).unwrap();
        assert_eq!(fx, Effects { add_page: Some(DOCS), ..Default::default() });
        assert_eq!(w.mcp_target(), Ok(DOCS));
        assert_eq!(pane_bookmarks(&w), [Some(MAIL as u64), None]);
        assert!(w.is_loaded(DOCS));
        // 再選一次不會重建頁面。
        assert_eq!(w.select_page(DOCS, None).unwrap(), Effects::default());
    }

    #[test]
    fn select_page_with_pane_shows_it_without_moving_focus() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        let fx = w.select_page(DOCS, Some(1)).unwrap();
        assert_eq!(fx, Effects { relayout: true, add_page: Some(DOCS), ..Default::default() });
        assert_eq!(w.focus(), 0);
        assert_eq!(pane_bookmarks(&w), [Some(MAIL as u64), Some(DOCS as u64)]);
    }

    #[test]
    fn select_page_moves_a_page_from_another_pane_and_replaces_the_content() {
        let mut w = ws();
        w.open_bookmark(MAIL);
        w.select_page(DOCS, Some(1)).unwrap();
        let fx = w.select_page(MAIL, Some(1)).unwrap();
        assert_eq!(fx, Effects { relayout: true, ..Default::default() });
        assert_eq!(pane_bookmarks(&w), [None, Some(MAIL as u64)]);
        assert!(w.is_loaded(DOCS), "被換掉的頁面退到背景");
        assert_eq!(w.select_page(MAIL, Some(1)).unwrap(), Effects::default());
    }

    #[test]
    fn select_page_errors_change_nothing() {
        let mut w = ws();
        w.select_page(MAIL, None).unwrap();
        assert!(w.select_page(999, None).is_err());
        assert!(w.select_page(DOCS, Some(2)).unwrap_err().contains("只有 2 格"));
        assert_eq!(w.mcp_target(), Ok(MAIL));
        assert!(!w.is_loaded(DOCS));
    }

    #[test]
    fn user_actions_do_not_change_the_target() {
        let mut w = ws();
        w.select_page(MAIL, Some(0)).unwrap();
        w.focus_pane(1);
        w.open_bookmark(VIDEO);
        w.focus_bookmark(MAIL);
        w.open_bookmark(CART);
        w.set_layout(1);
        assert_eq!(w.mcp_target(), Ok(MAIL));
    }

    #[test]
    fn target_is_cleared_when_closed_or_deleted() {
        let mut w = ws();
        assert!(w.mcp_target().is_err());

        w.select_page(MAIL, None).unwrap();
        w.close_bookmark(DOCS);
        assert_eq!(w.mcp_target(), Ok(MAIL), "關別的頁面不影響目標");
        w.close_bookmark(MAIL);
        assert!(w.mcp_target().is_err());

        w.select_page(DOCS, None).unwrap();
        w.open_manage(Tab::Bookmarks);
        w.ask_delete_bookmark(DOCS);
        w.confirm();
        assert!(w.mcp_target().is_err());

        w.select_page(VIDEO, None).unwrap();
        w.ask_delete_profile(2);
        w.confirm();
        assert!(w.mcp_target().is_err());
    }

    #[test]
    fn page_list_reports_state_url_target_and_filters_by_profile() {
        let mut w = ws();
        w.select_page(MAIL, Some(1)).unwrap();
        w.set_url(MAIL, "https://mail.example.com/inbox".into());
        w.select_page(DOCS, None).unwrap();
        let all = w.page_list(None).unwrap();
        let states: Vec<_> = all.as_array().unwrap().iter().map(|p| p["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["pane 2", "background", "not_opened", "not_opened"]);
        assert_eq!(all[0]["url"], "https://mail.example.com/inbox");
        assert_eq!(all[2]["url"], "https://video.example.com");
        assert_eq!((&all[0]["is_target"], &all[1]["is_target"]), (&false.into(), &true.into()));
        assert_eq!(w.page_list(Some(2)).unwrap().as_array().unwrap().len(), 1);
        assert_eq!(w.page_list(Some(3)).unwrap().as_array().unwrap().len(), 0);
        assert!(w.page_list(Some(99)).is_err());
    }

    #[test]
    fn reveal_target_prefers_an_empty_pane_then_the_unselected_one() {
        let mut w = ws();
        assert!(w.reveal_target().is_err());
        w.open_bookmark(MAIL);
        w.select_page(DOCS, None).unwrap();
        assert!(w.reveal_target().unwrap().relayout);
        assert_eq!(w.pane_of(DOCS), Some(1));
        assert_eq!(w.reveal_target().unwrap(), Effects::default());
        w.select_page(VIDEO, None).unwrap();
        w.reveal_target().unwrap();
        assert_eq!((w.pane_of(VIDEO), w.pane_of(MAIL), w.focus()), (Some(1), Some(0), 0));
    }

    #[test]
    fn profile_list_has_counts_and_no_data_dir() {
        let list = ws().profile_list();
        assert_eq!(list[0], serde_json::json!({ "profile_id": 1, "name": "Work", "bookmark_count": 2 }));
        assert_eq!(list[2]["bookmark_count"], 0);
    }
}
