//! 「工具呼叫要等頁面」的狀態機：主執行緒不能阻塞，所以每個呼叫存成一筆 `Pending`，
//! 事件（導覽開始、收到回應、載入完成、腳本結果、計時器）進來時往前推，回傳 Host 要做的 `Command`。
//!
//! 導覽分三個訊號：`navigating`（送出請求）、`committed`（收到回應）、`finished`（載入完成）。
//! 完成的條件是 `committed` 之後的 `finished`，這樣被取消的舊載入送來的 `finished` 不會算數。
use crate::api::mcp::ToolOutcome;
use crate::infra::native::{Image, Measure, Native};
use crate::infra::page_runtime;
use std::collections::HashMap;
use std::sync::mpsc::Sender;

/// 導覽類工具：多久都沒看到導覽開始，就當作沒有發生。
pub const NAV_GRACE_MS: u64 = 3_000;
/// 點擊、輸入之後：等一下看有沒有引發導覽。
pub const ACTION_GRACE_MS: u64 = 500;
/// 單一工具等頁面的上限（要小於 stdio 的 `CALL_TIMEOUT`）。
pub const DEADLINE_MS: u64 = 30_000;
pub const POLL_MS: u64 = 500;
/// 頁面剛放進窗格時，等它畫出來再截圖。
pub const PAINT_MS: u64 = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    Grace,
    Deadline,
    Poll,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    RunScript { token: u64, page: u32, script: String },
    Load { page: u32, url: String },
    Reload { page: u32 },
    Native { token: u64, page: u32, action: Native },
    Capture { token: u64, page: u32, measure: Measure },
    Start { token: u64, timer: Timer, ms: u64 },
}

/// 一次工具呼叫要做的事。`snapshot` 是做完後要附上最新頁面內容時用的腳本。
#[derive(Debug, PartialEq)]
pub enum Job {
    /// 開新網址。
    Navigate { url: String, snapshot: Option<String> },
    Back { script: String, snapshot: Option<String> },
    Reload { snapshot: Option<String> },
    /// 點擊、輸入、捲動：跑腳本，若引發導覽就等它載完。
    Act { script: String, snapshot: Option<String> },
    /// 讀取類：跑腳本，結果直接回傳。
    Read { script: String },
    /// 反覆跑腳本直到回 "1"。
    Until { script: String, seconds: f64, what: String },
    Sleep { seconds: f64 },
    /// 先跑 `prepare`（例如把焦點移到元素上），再做原生按鍵。
    Key { prepare: String, action: Native, snapshot: Option<String> },
    /// 截圖；`delayed` 表示頁面剛換到窗格裡，要等一下。
    Shot { delayed: bool },
    /// 座標是最近一次截圖的像素。
    ClickAt { x: f64, y: f64 },
}

#[derive(Debug, PartialEq)]
enum Stage {
    /// 導覽類：等載入完成。
    Loading,
    /// 動作腳本還沒回來。
    Acting,
    /// 動作做完了，看有沒有導覽。
    Settling,
    /// 原生輸入收尾：關掉頁面的「對話框靜音視窗」並取回攔到的訊息（見 `runtime.js` 的 `end_quiet`）。
    Dialogs,
    Reading,
    Polling { script: String, what: String },
    Sleeping,
    Preparing { action: Native },
    Measuring,
    Capturing { measure: Option<Measure> },
}

struct Pending {
    page: u32,
    reply: Sender<ToolOutcome>,
    stage: Stage,
    /// 已經累積、要放在結果最前面的文字。
    text: String,
    snapshot: Option<String>,
    navigating: bool,
    committed: bool,
    finished: bool,
    /// 導覽前的網址；`None` 表示不比較（動作類）。
    before: Option<String>,
    /// 原生輸入（按鍵、座標點擊）：前置腳本在頁面開了「對話框靜音視窗」，結束前要用 `end_quiet` 關掉並取回訊息。
    quiet: bool,
}

#[derive(Default)]
pub struct Waits {
    next: u64,
    map: HashMap<u64, Pending>,
    /// 每個頁面最近一次截圖：（當時的大小與位置, 圖寬, 圖高）。
    shots: HashMap<u32, (Measure, u32, u32)>,
}

impl Waits {
    pub fn begin(&mut self, page: u32, job: Job, current_url: &str, reply: Sender<ToolOutcome>) -> Vec<Command> {
        self.next += 1;
        let token = self.next;
        let mut p = Pending {
            page,
            reply,
            stage: Stage::Loading,
            text: String::new(),
            snapshot: None,
            navigating: false,
            committed: false,
            finished: false,
            before: None,
            quiet: false,
        };
        let deadline = |ms| Command::Start { token, timer: Timer::Deadline, ms };
        let grace = Command::Start { token, timer: Timer::Grace, ms: NAV_GRACE_MS };
        // 同一頁的舊導覽／動作不會再有自己的結果了。
        if matches!(job, Job::Navigate { .. } | Job::Back { .. } | Job::Reload { .. } | Job::Act { .. } | Job::Key { .. } | Job::ClickAt { .. }) {
            let old: Vec<u64> = self
                .map
                .iter()
                .filter(|(_, o)| o.page == page && matches!(o.stage, Stage::Loading | Stage::Preparing { .. } | Stage::Acting | Stage::Settling | Stage::Dialogs))
                .map(|(t, _)| *t)
                .collect();
            for t in old {
                self.fail(t, "被同一頁的新操作取代，沒有等到結果。");
            }
        }
        let cmds = match job {
            Job::Navigate { url, snapshot } => {
                p.snapshot = snapshot;
                p.before = Some(current_url.to_string());
                vec![Command::Load { page, url }, grace, deadline(DEADLINE_MS)]
            }
            Job::Back { script, snapshot } => {
                p.snapshot = snapshot;
                p.before = Some(current_url.to_string());
                vec![Command::RunScript { token, page, script }, grace, deadline(DEADLINE_MS)]
            }
            Job::Reload { snapshot } => {
                p.snapshot = snapshot;
                p.before = Some(current_url.to_string());
                vec![Command::Reload { page }, grace, deadline(DEADLINE_MS)]
            }
            Job::Act { script, snapshot } => {
                p.snapshot = snapshot;
                p.stage = Stage::Acting;
                vec![Command::RunScript { token, page, script }, deadline(DEADLINE_MS)]
            }
            Job::Read { script } => {
                p.stage = Stage::Reading;
                vec![Command::RunScript { token, page, script }, deadline(DEADLINE_MS)]
            }
            Job::Until { script, seconds, what } => {
                p.stage = Stage::Polling { script: script.clone(), what };
                vec![Command::RunScript { token, page, script }, deadline((seconds * 1000.0) as u64)]
            }
            Job::Sleep { seconds } => {
                p.stage = Stage::Sleeping;
                p.text = format!("已等待 {seconds} 秒。");
                vec![deadline((seconds * 1000.0) as u64)]
            }
            Job::Key { prepare, action, snapshot } => {
                p.snapshot = snapshot;
                p.quiet = true;
                p.stage = Stage::Preparing { action };
                vec![Command::RunScript { token, page, script: prepare }, deadline(DEADLINE_MS)]
            }
            Job::Shot { delayed } => {
                p.stage = Stage::Measuring;
                let first = if delayed {
                    Command::Start { token, timer: Timer::Poll, ms: PAINT_MS }
                } else {
                    Command::RunScript { token, page, script: measure_script() }
                };
                vec![first, deadline(DEADLINE_MS)]
            }
            Job::ClickAt { x, y } => {
                let Some((m, w, h)) = self.shots.get(&page) else {
                    let _ = p.reply.send(ToolOutcome::Error("還沒有這個頁面的截圖。請先執行 browser_screenshot。".to_string()));
                    return Vec::new();
                };
                if !(0.0..f64::from(*w)).contains(&x) || !(0.0..f64::from(*h)).contains(&y) {
                    let _ = p.reply.send(ToolOutcome::Error(format!("座標超出截圖範圍（{w}×{h}）。")));
                    return Vec::new();
                }
                let action = Native::Click { x: x * m.w / f64::from(*w), y: y * m.h / f64::from(*h) };
                let script = page_runtime::call("check_click", serde_json::json!({ "expected": m }));
                p.quiet = true;
                p.stage = Stage::Preparing { action };
                vec![Command::RunScript { token, page, script }, deadline(DEADLINE_MS)]
            }
        };
        self.map.insert(token, p);
        cmds
    }

    pub fn navigating(&mut self, page: u32) {
        for p in self.map.values_mut().filter(|p| p.page == page) {
            p.navigating = true;
        }
    }

    pub fn committed(&mut self, page: u32) {
        for p in self.map.values_mut().filter(|p| p.page == page) {
            p.committed = true;
            p.finished = false;
        }
    }

    pub fn finished(&mut self, page: u32, url: &str) -> Vec<Command> {
        let done: Vec<u64> = self.map.iter().filter(|(_, p)| p.page == page && p.committed).map(|(t, _)| *t).collect();
        let mut cmds = Vec::new();
        for token in done {
            let Some(p) = self.map.get_mut(&token) else { continue };
            p.finished = true;
            if matches!(p.stage, Stage::Loading | Stage::Settling) {
                cmds.extend(self.succeed_navigation(token, url));
            }
        }
        cmds
    }

    /// 腳本回傳值：`Ok` 是腳本的文字結果，`Err` 是給 AI 看的錯誤。
    pub fn script(&mut self, token: u64, result: Result<String, String>, url: &str) -> Vec<Command> {
        let Some(p) = self.map.get_mut(&token) else { return Vec::new() };
        match (&p.stage, result) {
            // history.back() 的回傳值不重要。
            (Stage::Loading, _) => Vec::new(),
            (Stage::Polling { .. }, Ok(v)) if v == "1" => {
                let Stage::Polling { what, .. } = &p.stage else { unreachable!() };
                let msg = format!("{what}。");
                self.done(token, ToolOutcome::Text(msg));
                Vec::new()
            }
            // 頁面正在換時腳本可能失敗，繼續等到逾時。
            (Stage::Polling { .. }, _) => vec![Command::Start { token, timer: Timer::Poll, ms: POLL_MS }],
            // 原生輸入收尾：取回「對話框靜音視窗」攔到的訊息，接在結果後面。
            (Stage::Dialogs, Ok(v)) => {
                if !v.is_empty() {
                    let sep = if p.text.is_empty() { "" } else { "\n" };
                    p.text = format!("{}{sep}{v}", p.text);
                }
                self.finish_with_snapshot(token)
            }
            // 動作剛讓頁面換頁時，舊頁面的視窗已經沒了、新頁面的腳本可能跑不起來：沒有訊息可取，照常收尾。
            (Stage::Dialogs, Err(_)) => self.finish_with_snapshot(token),
            (_, Err(e)) => {
                self.fail(token, &e);
                Vec::new()
            }
            (Stage::Reading, Ok(v)) => {
                let text = std::mem::take(&mut p.text);
                self.done(token, ToolOutcome::Text(text + &v));
                Vec::new()
            }
            (Stage::Preparing { action }, Ok(_)) => {
                let action = action.clone();
                p.stage = Stage::Acting;
                vec![Command::Native { token, page: p.page, action }]
            }
            (Stage::Measuring, Ok(v)) => match serde_json::from_str::<Measure>(&v) {
                Ok(measure) => {
                    p.stage = Stage::Capturing { measure: Some(measure.clone()) };
                    vec![Command::Capture { token, page: p.page, measure }]
                }
                Err(_) => {
                    self.fail(token, "截圖失敗：讀不到頁面大小。");
                    Vec::new()
                }
            },
            (Stage::Acting, Ok(v)) => {
                p.text = v;
                p.stage = Stage::Settling;
                if p.finished {
                    self.succeed_navigation(token, url)
                } else if p.navigating || p.committed {
                    Vec::new()
                } else {
                    vec![Command::Start { token, timer: Timer::Grace, ms: ACTION_GRACE_MS }]
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn captured(&mut self, token: u64, result: Result<Image, String>) {
        let Some(p) = self.map.get_mut(&token) else { return };
        let Stage::Capturing { measure } = &mut p.stage else { return };
        match (result, measure.take()) {
            (Ok(img), Some(m)) => {
                let text = format!("截圖 {}×{}。browser_click_at 用這張圖的像素座標。", img.width, img.height);
                self.shots.insert(p.page, (m, img.width, img.height));
                self.done(token, ToolOutcome::Image { data: img.data, text });
            }
            (Err(e), _) => self.fail(token, &e),
            (Ok(_), None) => {}
        }
    }

    pub fn timer(&mut self, token: u64, timer: Timer, url: &str) -> Vec<Command> {
        let Some(p) = self.map.get(&token) else { return Vec::new() };
        let started = p.navigating || p.committed;
        match (timer, &p.stage) {
            (Timer::Poll, Stage::Polling { script, .. }) => vec![Command::RunScript { token, page: p.page, script: script.clone() }],
            (Timer::Poll, Stage::Measuring) => vec![Command::RunScript { token, page: p.page, script: measure_script() }],
            (Timer::Grace, Stage::Settling) if !started => self.finish_with_snapshot(token),
            (Timer::Grace, Stage::Loading) if !started => {
                // 只換 #片段之類的同頁導覽不會有載入事件。
                if p.before.as_deref() != Some(url) {
                    self.succeed_navigation(token, url)
                } else {
                    self.fail(token, &format!("沒有發生導覽（可能沒有上一頁，或網址相同）。目前網址：{url}"));
                    Vec::new()
                }
            }
            (Timer::Deadline, Stage::Sleeping) => {
                let text = p.text.clone();
                self.done(token, ToolOutcome::Text(text));
                Vec::new()
            }
            (Timer::Deadline, Stage::Polling { what, .. }) => {
                let msg = format!("逾時：沒有等到「{what}」。");
                self.fail(token, &msg);
                Vec::new()
            }
            (Timer::Deadline, _) => {
                let msg = format!(
                    "頁面沒有在 {} 秒內回應。可能還在載入，也可能被對話框擋住（例如 alert、confirm、prompt，或「離開此頁？」的確認框）：\
                     這類對話框工具看不到也按不了，請先在視窗裡處理，再用 browser_snapshot 看目前狀態。目前網址：{url}",
                    DEADLINE_MS / 1000
                );
                self.fail(token, &msg);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// 頁面被關閉、刪除或重建。
    pub fn removed(&mut self, page: u32) {
        self.shots.remove(&page);
        let gone: Vec<u64> = self.map.iter().filter(|(_, p)| p.page == page).map(|(t, _)| *t).collect();
        for token in gone {
            self.fail(token, "頁面已被關閉或重建。");
        }
    }

    pub fn page_of(&self, token: u64) -> Option<u32> {
        self.map.get(&token).map(|p| p.page)
    }

    fn succeed_navigation(&mut self, token: u64, url: &str) -> Vec<Command> {
        // WebKitGTK 連線失敗時停在 about:blank。
        if url == "about:blank" {
            self.fail(token, "載入失敗：頁面停在 about:blank（連不上網站，或網址不存在）。");
            return Vec::new();
        }
        if let Some(p) = self.map.get_mut(&token) {
            let sep = if p.text.is_empty() { "" } else { "\n" };
            p.text = format!("{}{sep}目前網址：{url}", p.text);
        }
        self.finish_with_snapshot(token)
    }

    fn finish_with_snapshot(&mut self, token: u64) -> Vec<Command> {
        let Some(p) = self.map.get_mut(&token) else { return Vec::new() };
        // 原生輸入（按鍵、座標點擊）：收尾前先關掉頁面的「對話框靜音視窗」並取回攔到的訊息；
        // 結果回來後（`script` 的 `Stage::Dialogs`）會再回到這裡繼續。
        if p.quiet {
            p.quiet = false;
            p.stage = Stage::Dialogs;
            let script = page_runtime::call("end_quiet", serde_json::json!({}));
            return vec![Command::RunScript { token, page: p.page, script }];
        }
        match p.snapshot.take() {
            Some(script) => {
                p.stage = Stage::Reading;
                p.text.push_str("\n\n--- page snapshot ---\n");
                vec![Command::RunScript { token, page: p.page, script }]
            }
            None => {
                let text = std::mem::take(&mut p.text);
                self.done(token, ToolOutcome::Text(text));
                Vec::new()
            }
        }
    }

    fn fail(&mut self, token: u64, msg: &str) {
        self.done(token, ToolOutcome::Error(msg.to_string()));
    }

    fn done(&mut self, token: u64, outcome: ToolOutcome) {
        if let Some(p) = self.map.remove(&token) {
            // client 可能已經逾時離開。
            let _ = p.reply.send(outcome);
        }
    }
}

fn measure_script() -> String {
    page_runtime::call("measure", serde_json::json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};

    fn start(job: Job, url: &str) -> (Waits, Receiver<ToolOutcome>, Vec<Command>) {
        let mut w = Waits::default();
        let (tx, rx) = channel();
        let cmds = w.begin(7, job, url, tx);
        (w, rx, cmds)
    }

    fn nav() -> Job {
        Job::Navigate { url: "https://b/".into(), snapshot: None }
    }

    fn text(rx: &Receiver<ToolOutcome>) -> String {
        match rx.try_recv().expect("應該已經回覆") {
            ToolOutcome::Text(t) => t,
            other => panic!("{other:?}"),
        }
    }

    fn failed(rx: &Receiver<ToolOutcome>) -> bool {
        matches!(rx.try_recv(), Ok(ToolOutcome::Error(_)))
    }

    #[test]
    fn navigation_completes_on_finished_after_committed() {
        let (mut w, rx, _) = start(nav(), "https://a/");
        w.navigating(7);
        // 被取消的舊載入送來的 finished 不算。
        w.finished(7, "https://a/");
        assert!(rx.try_recv().is_err());
        w.timer(1, Timer::Grace, "https://a/");
        assert!(rx.try_recv().is_err(), "慢的網站只要開始導覽就繼續等");
        w.committed(7);
        w.finished(7, "https://b/");
        assert!(text(&rx).contains("https://b/"));
    }

    #[test]
    fn ending_on_about_blank_is_a_failed_load() {
        let (mut w, rx, _) = start(nav(), "https://a/");
        w.committed(7);
        w.finished(7, "about:blank");
        assert!(failed(&rx));
    }

    #[test]
    fn no_navigation_is_an_error_unless_the_url_changed() {
        let (mut w, rx, _) = start(Job::Back { script: "x".into(), snapshot: None }, "https://a/");
        w.timer(1, Timer::Grace, "https://a/");
        assert!(failed(&rx));
        let (mut w, rx, _) = start(nav(), "https://a/");
        w.timer(1, Timer::Grace, "https://a/#x");
        assert!(text(&rx).contains("#x"));
    }

    #[test]
    fn action_without_navigation_finishes_after_the_grace_period_with_snapshot() {
        let (mut w, rx, _) = start(Job::Act { script: "click".into(), snapshot: Some("snap".into()) }, "https://a/");
        let cmds = w.script(1, Ok("已點擊".into()), "https://a/");
        assert_eq!(cmds, [Command::Start { token: 1, timer: Timer::Grace, ms: ACTION_GRACE_MS }]);
        let cmds = w.timer(1, Timer::Grace, "https://a/");
        assert_eq!(cmds, [Command::RunScript { token: 1, page: 7, script: "snap".into() }]);
        w.script(1, Ok("內容".into()), "https://a/");
        assert_eq!(text(&rx), "已點擊\n\n--- page snapshot ---\n內容");
    }

    #[test]
    fn action_that_navigates_waits_for_the_load() {
        let (mut w, rx, _) = start(Job::Act { script: "click".into(), snapshot: None }, "https://a/");
        w.navigating(7);
        assert!(w.script(1, Ok("已點擊".into()), "https://a/").is_empty());
        w.committed(7);
        w.finished(7, "https://c/");
        assert_eq!(text(&rx), "已點擊\n目前網址：https://c/");
    }

    #[test]
    fn script_errors_removal_replacement_and_deadline_fail_the_call() {
        let (mut w, rx, _) = start(Job::Read { script: "x".into() }, "");
        w.script(1, Err("ref 失效".into()), "");
        assert!(failed(&rx));
        let (mut w, rx, _) = start(nav(), "");
        w.removed(7);
        assert!(failed(&rx));
        let (mut w, rx, _) = start(nav(), "");
        let (tx2, _rx2) = channel();
        w.begin(7, nav(), "", tx2);
        assert!(failed(&rx));
        let (mut w, rx, _) = start(nav(), "");
        w.timer(1, Timer::Deadline, "");
        assert!(failed(&rx));
    }

    #[test]
    fn polling_repeats_until_true_or_times_out() {
        let job = || Job::Until { script: "has".into(), seconds: 2.0, what: "出現文字".into() };
        let (mut w, rx, _) = start(job(), "");
        assert_eq!(w.script(1, Ok("0".into()), ""), [Command::Start { token: 1, timer: Timer::Poll, ms: POLL_MS }]);
        assert_eq!(w.timer(1, Timer::Poll, ""), [Command::RunScript { token: 1, page: 7, script: "has".into() }]);
        w.script(1, Ok("1".into()), "");
        assert_eq!(text(&rx), "出現文字。");
        let (mut w, rx, _) = start(job(), "");
        w.timer(1, Timer::Deadline, "");
        assert!(failed(&rx));
    }

    #[test]
    fn click_at_needs_a_screenshot_and_converts_image_pixels() {
        let (mut w, rx, _) = start(Job::ClickAt { x: 1.0, y: 1.0 }, "");
        assert!(failed(&rx));
        let (tx, rx) = channel();
        w.begin(7, Job::Shot { delayed: false }, "", tx);
        let measure = r#"{"w":2000,"h":1000,"sx":0,"sy":0,"dpr":1,"url":"u"}"#;
        assert!(matches!(w.script(2, Ok(measure.into()), "")[..], [Command::Capture { token: 2, .. }]));
        w.captured(2, Ok(Image { data: "x".into(), width: 1000, height: 500 }));
        assert!(matches!(rx.try_recv(), Ok(ToolOutcome::Image { .. })));
        let (tx, _rx) = channel();
        w.begin(7, Job::ClickAt { x: 100.0, y: 50.0 }, "", tx);
        assert_eq!(
            w.script(3, Ok(String::new()), ""),
            [Command::Native { token: 3, page: 7, action: Native::Click { x: 200.0, y: 100.0 } }]
        );
        let (tx, rx) = channel();
        w.begin(7, Job::ClickAt { x: 1000.0, y: 0.0 }, "", tx);
        assert!(failed(&rx));
    }

    /// 一次原生按鍵：prepare → 原生動作 → 動作回報（`text`）。回傳此時的狀態機。
    fn native_key(snapshot: Option<&str>) -> (Waits, Receiver<ToolOutcome>) {
        let job = Job::Key { prepare: "focus".into(), action: Native::Click { x: 1.0, y: 1.0 }, snapshot: snapshot.map(Into::into) };
        let (mut w, rx, _) = start(job, "https://a/");
        assert!(matches!(w.script(1, Ok(String::new()), "https://a/")[..], [Command::Native { token: 1, .. }]));
        (w, rx)
    }

    fn end_quiet_command() -> Command {
        Command::RunScript { token: 1, page: 7, script: page_runtime::call("end_quiet", serde_json::json!({})) }
    }

    #[test]
    fn native_input_collects_dialog_messages_before_replying() {
        let (mut w, rx) = native_key(None);
        // 動作做完、沒有導覽：寬限時間到了先取對話框訊息，還不能回覆。
        assert_eq!(w.script(1, Ok("已按下 Enter。".into()), "https://a/"), [Command::Start { token: 1, timer: Timer::Grace, ms: ACTION_GRACE_MS }]);
        assert_eq!(w.timer(1, Timer::Grace, "https://a/"), [end_quiet_command()]);
        assert!(rx.try_recv().is_err());
        assert!(w.script(1, Ok("頁面跳出對話框 confirm（已按取消）：確定刪除？".into()), "https://a/").is_empty());
        assert_eq!(text(&rx), "已按下 Enter。\n頁面跳出對話框 confirm（已按取消）：確定刪除？");
    }

    #[test]
    fn native_input_without_a_dialog_keeps_the_plain_result() {
        let (mut w, rx) = native_key(None);
        w.script(1, Ok("已按下 Enter。".into()), "https://a/");
        w.timer(1, Timer::Grace, "https://a/");
        w.script(1, Ok(String::new()), "https://a/");
        assert_eq!(text(&rx), "已按下 Enter。");
    }

    #[test]
    fn native_input_that_navigates_also_collects_dialogs_and_then_the_snapshot() {
        let (mut w, rx) = native_key(Some("snap"));
        w.navigating(7);
        w.script(1, Ok("已按下 Enter。".into()), "https://a/");
        w.committed(7);
        assert_eq!(w.finished(7, "https://c/"), [end_quiet_command()]);
        let cmds = w.script(1, Ok("頁面跳出對話框 alert：嗨".into()), "https://c/");
        assert_eq!(cmds, [Command::RunScript { token: 1, page: 7, script: "snap".into() }]);
        w.script(1, Ok("內容".into()), "https://c/");
        assert_eq!(text(&rx), "已按下 Enter。\n目前網址：https://c/\n頁面跳出對話框 alert：嗨\n\n--- page snapshot ---\n內容");
    }

    #[test]
    fn a_failed_dialog_lookup_does_not_fail_the_tool() {
        // 動作讓頁面換頁，取訊息的腳本跑不起來：結果照常回覆。
        let (mut w, rx) = native_key(None);
        w.script(1, Ok("已按下 Enter。".into()), "https://a/");
        w.timer(1, Timer::Grace, "https://a/");
        w.script(1, Err("頁面沒有回傳結果".into()), "https://a/");
        assert_eq!(text(&rx), "已按下 Enter。");
    }

    #[test]
    fn page_script_actions_do_not_open_a_quiet_window() {
        // 點擊、輸入這類頁面腳本動作自己用 quietly 攔對話框，收尾時不需要 end_quiet。
        let (mut w, rx, _) = start(Job::Act { script: "click".into(), snapshot: None }, "https://a/");
        w.script(1, Ok("已點擊".into()), "https://a/");
        assert!(w.timer(1, Timer::Grace, "https://a/").is_empty());
        assert_eq!(text(&rx), "已點擊");
    }

    #[test]
    fn click_at_uses_the_same_dialog_collection() {
        let (mut w, _rx, _) = start(Job::Shot { delayed: false }, "");
        let measure = r#"{"w":100,"h":100,"sx":0,"sy":0,"dpr":1,"url":"u"}"#;
        w.script(1, Ok(measure.into()), "");
        w.captured(1, Ok(Image { data: "x".into(), width: 100, height: 100 }));
        let (tx, rx) = channel();
        w.begin(7, Job::ClickAt { x: 10.0, y: 10.0 }, "https://a/", tx);
        w.script(2, Ok(String::new()), "https://a/");
        w.script(2, Ok("已點擊。".into()), "https://a/");
        let cmds = w.timer(2, Timer::Grace, "https://a/");
        assert!(matches!(&cmds[..], [Command::RunScript { token: 2, script, .. }] if script.contains("end_quiet")));
        w.script(2, Ok("頁面跳出對話框 alert：x".into()), "https://a/");
        assert_eq!(text(&rx), "已點擊。\n頁面跳出對話框 alert：x");
    }

    #[test]
    fn deadline_message_names_dialogs_and_the_limit() {
        let (mut w, rx, _) = start(Job::Act { script: "click".into(), snapshot: None }, "https://a/");
        w.timer(1, Timer::Deadline, "https://a/");
        match rx.try_recv().unwrap() {
            ToolOutcome::Error(m) => {
                assert!(m.contains("對話框") && m.contains("30 秒") && m.contains("https://a/"), "{m}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn sleep_replies_at_the_deadline() {
        let (mut w, rx, _) = start(Job::Sleep { seconds: 1.0 }, "");
        w.timer(1, Timer::Deadline, "");
        assert_eq!(text(&rx), "已等待 1 秒。");
    }
}
