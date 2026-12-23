//! 匯出／匯入的執行流程。cookie 直接向瀏覽器引擎讀寫；localStorage 只能在同一個 origin 的頁面裡存取，
//! 所以逐一用隱藏頁面開啟各網站的 /robots.txt（通常很小、不需要登入），再執行腳本讀寫。
//! 注意：這是真的在載入該網站的回應，網站可以把 /robots.txt 回成 HTML 並執行自己的腳本，所以載入後
//! 會先確認沒有被導去別的 origin（`probe_loaded`），讀回來的 localStorage 一律當不可信的資料；
//! 要處理的網站數量有上限（`transfer::MAX_ORIGINS`），使用者也可以隨時取消（`cancel_transfer`）。
use super::{profile_context, Host, ProfileFile};
use crate::api::ipc::UserEvent;
use crate::infra::debug;
use crate::service::cleanup;
use crate::service::transfer::{self, BookmarkEntry, CookieEntry, EXTENSION};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use wry::cookie::time::OffsetDateTime;
use wry::cookie::{Cookie, Expiration, SameSite};
use wry::{PageLoadEvent, WebView, WebViewBuilder};

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// debug 建置的除錯模式下指定檔案路徑、略過對話框，讓自動測試可以跑（release 建置沒有這個行為）。
const ENV_DEBUG_FILE: &str = "WEB_SANDBOX_TRANSFER_FILE";

/// 隱藏頁面的序號：整個程式共用一個遞增計數，不是每個作業都從 0 開始。
/// 這樣取消之後才到的逾時事件，不會剛好對上下一個作業的同一個序號而被誤判成它自己的逾時。
fn next_seq() -> u32 {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    SEQ.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

pub(super) struct Job {
    profile_id: u32,
    /// Some：匯出到這個檔案；None：匯入。
    export_to: Option<PathBuf>,
    file: ProfileFile,
    queue: VecDeque<String>,
    failed: Vec<String>,
    /// 目前的隱藏頁面；seq 用來丟掉逾時後才到的事件。
    probe: Option<WebView>,
    origin: String,
    seq: u32,
}

/// 除錯用：直接指定匯出／匯入的檔案路徑，略過所有對話框。只有 debug 建置且設了 `WEB_SANDBOX_DEBUG` 才有效。
fn debug_file_override() -> Option<PathBuf> {
    if !debug::enabled() {
        return None;
    }
    std::env::var_os(ENV_DEBUG_FILE).map(PathBuf::from)
}

/// 匯出檔沒有加密：寫檔「之前」先讓使用者看過警告並同意，取消就不匯出（連選檔對話框都不會出現）。
fn confirm_plaintext_export(profile_name: &str) -> bool {
    if debug_file_override().is_some() {
        return true;
    }
    let permissions = if cfg!(unix) {
        "檔案權限會設成只有你本人能讀寫。"
    } else {
        "Windows 上不會另外限制檔案權限，誰讀得到要看你存放的資料夾。"
    };
    let message = format!(
        "「{profile_name}」的匯出檔不會加密。\n\n\
         檔案會包含這個 profile 所有網站的 cookie（包括網頁腳本讀不到的 HttpOnly 登入憑證）與 localStorage（常見的登入 token 也在裡面）。\
         任何拿到這個檔案的人，不需要密碼就能用這些登入狀態進入你的帳號。\n\n\
         {permissions}請只存到你信任的位置，不要放在雲端同步或共用的資料夾，用完就刪掉。\n\n\
         要繼續匯出嗎？"
    );
    native_confirm("匯出前請確認", &message)
}

fn pick_file(save_name: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = debug_file_override() {
        return Some(p);
    }
    let safe_name = save_name.map(|n| {
        let safe: String = n.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
        format!("{safe}.{EXTENSION}")
    });
    native_dialog(safe_name)
}

/// Linux：rfd 的同步 gtk3 對話框會另開一條 GTK 執行緒，跟 tao 在主執行緒跑的 GTK 主迴圈互相等待，
/// 整個視窗會卡死、對話框也不會出現。這裡直接在主執行緒用 gtk 的 FileChooserDialog（巢狀主迴圈）。
#[cfg(target_os = "linux")]
fn native_dialog(save_name: Option<String>) -> Option<PathBuf> {
    use gtk::prelude::*;
    let (title, action, accept) = match save_name {
        Some(_) => ("匯出 Profile", gtk::FileChooserAction::Save, "儲存"),
        None => ("匯入 Profile", gtk::FileChooserAction::Open, "開啟"),
    };
    let dialog = gtk::FileChooserDialog::new(Some(title), None::<&gtk::Window>, action);
    dialog.add_button("取消", gtk::ResponseType::Cancel);
    dialog.add_button(accept, gtk::ResponseType::Accept);
    dialog.set_default_response(gtk::ResponseType::Accept);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("web-sandbox profile"));
    filter.add_pattern(&format!("*.{EXTENSION}"));
    FileChooserExt::add_filter(&dialog, filter);
    if let Some(n) = &save_name {
        dialog.set_do_overwrite_confirmation(true);
        dialog.set_current_name(n);
    }
    let picked = (dialog.run() == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
    dialog.close();
    // 讓 GTK 把對話框真的收掉再回去，避免殘留在畫面上。
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    picked
}

#[cfg(not(target_os = "linux"))]
fn native_dialog(save_name: Option<String>) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter("web-sandbox profile", &[EXTENSION]);
    match save_name {
        Some(n) => dialog.set_file_name(n).save_file(),
        None => dialog.pick_file(),
    }
}

/// Linux：跟上面的檔案對話框一樣直接在主執行緒用 gtk 的對話框（巢狀主迴圈），不用 rfd。
#[cfg(target_os = "linux")]
fn native_confirm(title: &str, message: &str) -> bool {
    use gtk::prelude::*;
    let dialog = gtk::MessageDialog::new(None::<&gtk::Window>, gtk::DialogFlags::MODAL, gtk::MessageType::Warning, gtk::ButtonsType::None, message);
    dialog.set_title(title);
    dialog.add_button("取消", gtk::ResponseType::Cancel);
    dialog.add_button("仍要匯出", gtk::ResponseType::Accept);
    // 預設按鈕是「取消」，不小心按 Enter 不會匯出。
    dialog.set_default_response(gtk::ResponseType::Cancel);
    let accepted = dialog.run() == gtk::ResponseType::Accept;
    dialog.close();
    // 讓 GTK 把對話框真的收掉再回去，避免殘留在畫面上。
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    accepted
}

#[cfg(not(target_os = "linux"))]
fn native_confirm(title: &str, message: &str) -> bool {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    let answer = MessageDialog::new().set_level(MessageLevel::Warning).set_title(title).set_description(message).set_buttons(MessageButtons::YesNo).show();
    matches!(answer, MessageDialogResult::Yes)
}

fn to_entry(c: &Cookie<'_>) -> CookieEntry {
    CookieEntry {
        name: c.name().into(),
        value: c.value().into(),
        domain: c.domain().unwrap_or_default().into(),
        path: c.path().unwrap_or("/").into(),
        expires: c.expires_datetime().map(|d| d.unix_timestamp()),
        secure: c.secure().unwrap_or(false),
        http_only: c.http_only().unwrap_or(false),
        same_site: match c.same_site() {
            Some(SameSite::Strict) => "strict",
            Some(SameSite::None) => "none",
            _ => "lax",
        }
        .into(),
    }
}

fn to_cookie(e: &CookieEntry) -> Cookie<'static> {
    // Chromium（Windows）拒收沒有 Secure 的 SameSite=None，WebKitGTK 匯出的未指定值會是這樣。
    let same_site = match e.same_site.as_str() {
        "strict" => SameSite::Strict,
        "none" if e.secure => SameSite::None,
        _ => SameSite::Lax,
    };
    let mut b = Cookie::build((e.name.clone(), e.value.clone()))
        .domain(e.domain.clone())
        .path(e.path.clone())
        .secure(e.secure)
        .http_only(e.http_only)
        .same_site(same_site);
    if let Some(t) = e.expires.and_then(|t| OffsetDateTime::from_unix_timestamp(t).ok()) {
        b = b.expires(Expiration::DateTime(t));
    }
    b.build()
}

impl Host {
    pub(super) fn start_export(&mut self, id: u32) {
        let Some(p) = self.ws.store.profile(id).cloned() else { return };
        let bookmarks: Vec<BookmarkEntry> = self
            .ws
            .store
            .data
            .bookmarks
            .iter()
            .filter(|b| b.profile_id == id)
            .map(|b| BookmarkEntry { name: b.name.clone(), url: b.url.clone(), alias: b.alias.clone() })
            .collect();
        let urls = bookmarks.iter().map(|b| b.url.as_str()).chain(self.ws.page_urls(id));
        let queue: VecDeque<String> = transfer::origins(urls).into_iter().collect();
        // 網站太多時（每個都要開一個隱藏頁面）在跳出任何對話框之前就說明，不要讓使用者白選一次檔案。
        if queue.len() > transfer::MAX_ORIGINS {
            let msg = format!("這個 profile 涉及 {} 個網站，超過匯出上限 {} 個，請先關閉部分頁面或刪掉不需要的 bookmark。", queue.len(), transfer::MAX_ORIGINS);
            self.ws.transfer_done(None, Err(msg));
            return self.push_state();
        }
        // 匯出檔沒有加密：先讓使用者看過警告並同意，才會跳出選檔對話框、才會寫出任何檔案。
        if !confirm_plaintext_export(&p.name) {
            return;
        }
        let Some(path) = pick_file(Some(&p.name)) else { return };
        let mut file = ProfileFile::new(p.name, bookmarks);

        let cookies = self.blank_view(id).and_then(|v| v.cookies().map_err(|e| e.to_string()));
        match cookies {
            Ok(list) => file.cookies = list.iter().map(to_entry).collect(),
            Err(e) => return self.finish(id, Err(format!("讀取 cookie 失敗：{e}"))),
        }
        self.job = Some(Job { profile_id: id, export_to: Some(path), file, queue, failed: vec![], probe: None, origin: String::new(), seq: 0 });
        self.next_probe();
    }

    pub(super) fn start_import(&mut self) {
        let Some(path) = pick_file(None) else { return };
        let file = match ProfileFile::read(&path) {
            Ok(f) => f,
            Err(e) => {
                self.ws.transfer_done(None, Err(e));
                return self.push_state();
            }
        };
        let marks: Vec<(String, String, String)> = file.bookmarks.iter().map(|b| (b.name.clone(), b.url.clone(), b.alias.clone())).collect();
        let id = match self.ws.store.import_profile(&file.name, &marks) {
            Ok((id, _)) => id,
            Err(e) => {
                self.ws.transfer_done(None, Err(e));
                return self.push_state();
            }
        };

        let mut failed = vec![];
        match self.blank_view(id) {
            Ok(view) => {
                for c in &file.cookies {
                    if view.set_cookie(&to_cookie(c)).is_err() {
                        failed.push(format!("cookie {}（{}）", c.name, c.domain));
                    }
                }
            }
            Err(e) => return self.finish(id, Err(format!("已建立 profile，但無法寫入瀏覽資料：{e}"))),
        }
        let queue = file.local_storage.keys().cloned().collect();
        self.job = Some(Job { profile_id: id, export_to: None, file, queue, failed, probe: None, origin: String::new(), seq: 0 });
        self.next_probe();
    }

    /// 不載入任何網站的隱藏頁面，只用來存取 profile 的 cookie。
    fn blank_view(&mut self, profile_id: u32) -> Result<WebView, String> {
        let profile = self.ws.store.profile(profile_id).cloned().ok_or("profile 不存在")?;
        let ctx = profile_context(&mut self.contexts, &self.webviews_dir, &profile);
        let builder = WebViewBuilder::new_with_web_context(ctx).with_visible(false).with_url("about:blank");
        let view = self.c.build(builder);
        self.c.raise(&self.overlay);
        Ok(view)
    }

    /// 開下一個網站；沒有了就收尾。
    fn next_probe(&mut self) {
        let Some(job) = self.job.as_mut() else { return };
        job.probe = None;
        job.seq = next_seq();
        let Some(origin) = job.queue.pop_front() else { return self.complete() };
        job.origin = origin.clone();
        let (seq, profile_id) = (job.seq, job.profile_id);
        let verb = if job.export_to.is_some() { "匯出" } else { "匯入" };
        self.ws.transfer_progress(format!("{verb}中：{origin}"));

        let loaded = self.proxy.clone();
        let Some(profile) = self.ws.store.profile(profile_id).cloned() else { return self.complete() };
        let ctx = profile_context(&mut self.contexts, &self.webviews_dir, &profile);
        let builder = WebViewBuilder::new_with_web_context(ctx)
            .with_visible(false)
            .with_url(format!("{origin}/robots.txt"))
            .with_on_page_load_handler(move |ev, url| {
                if let PageLoadEvent::Finished = ev {
                    let _ = loaded.send_event(UserEvent::ProbeLoaded(seq, url));
                }
            });
        let view = self.c.build(builder);
        self.c.raise(&self.overlay);
        if let Some(job) = self.job.as_mut() {
            job.probe = Some(view);
        }
        let timeout = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(PROBE_TIMEOUT);
            let _ = timeout.send_event(UserEvent::ProbeTimeout(seq));
        });
        self.push_state();
    }

    pub(super) fn probe_loaded(&mut self, seq: u32, url: &str) {
        let Some(job) = self.job.as_ref().filter(|j| j.seq == seq) else { return };
        // 被導到別的網站時不能讀寫，否則資料會記到錯的 origin。
        if transfer::origin_of(url).as_deref() != Some(job.origin.as_str()) {
            return self.probe_timeout(seq);
        }
        let script = match job.export_to {
            Some(_) => "(function(){try{return Object.entries(localStorage)}catch(e){return null}})()".to_string(),
            None => {
                let items: Vec<(&String, &String)> = job.file.local_storage.get(&job.origin).into_iter().flatten().collect();
                let data = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
                format!("(function(){{try{{for(const [k,v] of {data})localStorage.setItem(k,v);return []}}catch(e){{return null}}}})()")
            }
        };
        let done = self.proxy.clone();
        let Some(view) = &job.probe else { return };
        let sent = view.evaluate_script_with_callback(&script, move |r| {
            let _ = done.send_event(UserEvent::ProbeResult(seq, r));
        });
        if sent.is_err() {
            self.probe_timeout(seq);
        }
    }

    pub(super) fn probe_result(&mut self, seq: u32, json: &str) {
        let Some(job) = self.job.as_mut().filter(|j| j.seq == seq) else { return };
        match serde_json::from_str::<Vec<(String, String)>>(json) {
            Ok(items) => {
                if job.export_to.is_some() && !items.is_empty() {
                    let map: BTreeMap<String, String> = items.into_iter().collect();
                    job.file.local_storage.insert(job.origin.clone(), map);
                }
            }
            Err(_) => job.failed.push(job.origin.clone()),
        }
        self.next_probe();
    }

    /// 逾時或無法存取：記下來，繼續下一個。
    pub(super) fn probe_timeout(&mut self, seq: u32) {
        let Some(job) = self.job.as_mut().filter(|j| j.seq == seq) else { return };
        job.failed.push(job.origin.clone());
        self.next_probe();
    }

    fn complete(&mut self) {
        let Some(job) = self.job.take() else { return };
        let (b, c, s) = (job.file.bookmarks.len(), job.file.cookies.len(), job.file.local_storage.len());
        let mut message = match &job.export_to {
            Some(path) => match job.file.write(path) {
                Ok(()) => format!(
                    "已匯出 {b} 個 bookmark、{c} 個 cookie、{s} 個網站的 localStorage 到 {}。檔案含登入憑證，請妥善保管。",
                    path.display()
                ),
                Err(e) => return self.finish(job.profile_id, Err(e)),
            },
            None => format!("已匯入 {b} 個 bookmark、{c} 個 cookie、{s} 個網站的 localStorage。"),
        };
        if !job.failed.is_empty() {
            message.push_str(&format!(" 以下項目失敗：{}", job.failed.join("、")));
        }
        self.finish(job.profile_id, Ok(message));
    }

    /// 使用者取消進行中的匯出／匯入（按取消，或關閉面板）。
    /// 匯出：檔案要到最後才會寫出，所以取消時磁碟上不會留下任何東西。
    /// 匯入：這次匯入才建立的 profile 連同它的資料夾一起移除，不留下只匯入一半的資料。
    pub(super) fn cancel_transfer(&mut self) {
        let Some(job) = self.job.take() else { return };
        let (profile_id, importing) = (job.profile_id, job.export_to.is_none());
        // 隱藏頁面要先於它用的 WebContext 釋放（見 Host 欄位順序的說明）。
        drop(job);
        if !importing {
            self.ws.transfer_done(None, Ok("已取消匯出，沒有寫出任何檔案。".into()));
            return self.push_state();
        }
        self.contexts.remove(&profile_id);
        let data_dir = self.ws.store.profile(profile_id).map(|p| p.data_dir.clone());
        let result = match self.ws.store.delete_profile(profile_id) {
            Ok(_) => {
                if let Some(dir) = data_dir {
                    cleanup::delete_profile_dir(&self.webviews_dir, &dir);
                }
                Ok("已取消匯入，剛建立的 profile 已移除。".to_string())
            }
            Err(e) => Err(format!("已取消匯入，但無法移除剛建立的 profile：{e}")),
        };
        self.ws.transfer_done(None, result);
        self.push_state();
    }

    fn finish(&mut self, profile_id: u32, result: Result<String, String>) {
        debug::dlog!("[transfer] {result:?}");
        self.ws.transfer_done(Some(profile_id), result);
        self.push_state();
    }
}
