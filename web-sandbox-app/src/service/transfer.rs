//! Profile 匯出檔：與作業系統、瀏覽器引擎無關的 JSON。
//! 不能直接複製 profile 資料夾：WebKitGTK 與 WebView2 格式不同，Windows 的 cookie 還綁定本機加密。
use crate::service::store::{check_alias, check_name, check_url};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const FORMAT: &str = "web-sandbox-profile";
const VERSION: u32 = 1;
pub const EXTENSION: &str = "wsprofile";
const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// 一份檔案最多涵蓋幾個網站的 localStorage。匯出與匯入時每個網站都要開一個隱藏頁面去載入（最久 15 秒），
/// 沒有上限的話，一份惡意檔案就能讓程式長時間忙著連到任意網站。
pub const MAX_ORIGINS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub name: String,
    pub url: String,
    /// 舊版匯出檔沒有這欄。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alias: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookieEntry {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    /// Unix 秒；None 是 session cookie。
    pub expires: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
    /// "strict" / "lax" / "none"
    pub same_site: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub bookmarks: Vec<BookmarkEntry>,
    pub cookies: Vec<CookieEntry>,
    /// origin → key → value
    pub local_storage: BTreeMap<String, BTreeMap<String, String>>,
}

impl ProfileFile {
    pub fn new(name: String, bookmarks: Vec<BookmarkEntry>) -> ProfileFile {
        ProfileFile { format: FORMAT.into(), version: VERSION, name, bookmarks, cookies: vec![], local_storage: BTreeMap::new() }
    }

    /// 解析並驗證整份檔案；任何一項不合法就整份拒絕，不做部分匯入。
    pub fn parse(text: &str) -> Result<ProfileFile, String> {
        let mut f: ProfileFile = serde_json::from_str(text).map_err(|e| format!("不是有效的 profile 檔：{e}"))?;
        if f.format != FORMAT {
            return Err("不是 web-sandbox 的 profile 檔".into());
        }
        if f.version != VERSION {
            return Err(format!("不支援的檔案版本 {}", f.version));
        }
        // 網站數量先在這裡擋掉，不要等到逐一開隱藏頁面才發現。
        if f.local_storage.len() > MAX_ORIGINS {
            return Err(format!("檔案涵蓋 {} 個網站的 localStorage，超過上限 {MAX_ORIGINS} 個", f.local_storage.len()));
        }
        f.name = check_name(&f.name, "Profile")?;
        for b in &mut f.bookmarks {
            b.name = check_name(&b.name, "Bookmark")?;
            b.url = check_url(&b.url)?;
            b.alias = check_alias(&b.alias)?;
        }
        if f.local_storage.keys().any(|o| origin_of(o).as_deref() != Some(o.as_str())) {
            return Err("檔案裡有不合法的網站來源".into());
        }
        Ok(f)
    }

    pub fn read(path: &Path) -> Result<ProfileFile, String> {
        let len = std::fs::metadata(path).map_err(|e| format!("讀檔失敗：{e}"))?.len();
        if len > MAX_BYTES {
            return Err("檔案太大".into());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("讀檔失敗：{e}"))?;
        ProfileFile::parse(&text)
    }

    /// 先寫暫存檔再改名。檔案含登入憑證且沒有加密：Unix 上只讓本人讀寫；Windows 沒有額外限制，由所在資料夾決定。
    /// 暫存檔每次都重新建立（`create_new`）：不會沿用舊檔的權限，也不會跟著符號連結寫到別的地方。
    /// 寫入或改名失敗時一律刪掉暫存檔，不在磁碟上留下含憑證的殘檔。
    pub fn write(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("序列化失敗：{e}"))?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        // 上次失敗或被中斷留下的暫存檔（或符號連結）先移除；本來就沒有就算了。
        match std::fs::remove_file(&tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("寫檔失敗：無法清除舊的暫存檔：{e}")),
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let result = opts
            .open(&tmp)
            .and_then(|mut f| {
                std::io::Write::write_all(&mut f, json.as_bytes())?;
                f.sync_all()
            })
            .and_then(|_| std::fs::rename(&tmp, path));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("寫檔失敗：{e}"));
        }
        Ok(())
    }
}

/// http／https 網址的 origin（scheme://host[:port]）。
pub fn origin_of(u: &str) -> Option<String> {
    let u = url::Url::parse(u).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.origin().ascii_serialization())
}

pub fn origins<'a>(urls: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    urls.into_iter().filter_map(origin_of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProfileFile {
        let mut f = ProfileFile::new("工作".into(), vec![BookmarkEntry { name: "Mail".into(), url: "https://a.example/x".into(), alias: "m".into() }]);
        f.cookies.push(CookieEntry {
            name: "sid".into(), value: "1".into(), domain: ".a.example".into(), path: "/".into(),
            expires: None, secure: true, http_only: true, same_site: "lax".into(),
        });
        f.local_storage.insert("https://a.example".into(), [("k".to_string(), "值\n\"".to_string())].into());
        f
    }

    #[test]
    fn file_round_trips() {
        let path = std::env::temp_dir().join(format!("ws-transfer-{}.wsprofile", std::process::id()));
        sample().write(&path).unwrap();
        assert_eq!(ProfileFile::read(&path).unwrap(), sample());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_foreign_newer_or_invalid_files() {
        let bad = |edit: fn(&mut ProfileFile)| {
            let mut f = sample();
            edit(&mut f);
            ProfileFile::parse(&serde_json::to_string(&f).unwrap()).is_err()
        };
        assert!(ProfileFile::parse("{}").is_err());
        assert!(bad(|f| f.format = "other".into()));
        assert!(bad(|f| f.version = 2));
        assert!(bad(|f| f.name = " ".into()));
        assert!(bad(|f| f.bookmarks[0].url = "file:///etc/passwd".into()));
        assert!(bad(|f| {
            f.local_storage.insert("https://a.example/path".into(), BTreeMap::new());
        }));
    }

    #[test]
    fn rejects_files_covering_too_many_sites() {
        let with = |extra: usize| {
            let mut f = sample();
            for i in 0..extra {
                f.local_storage.insert(format!("https://site{i}.example"), BTreeMap::new());
            }
            ProfileFile::parse(&serde_json::to_string(&f).unwrap())
        };
        // sample() 已經有 1 個網站。
        assert!(with(MAX_ORIGINS - 1).is_ok(), "剛好到上限要接受");
        let err = with(MAX_ORIGINS).unwrap_err();
        assert!(err.contains("上限"), "{err}");
    }

    fn scratch_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ws-transfer-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn failed_write_leaves_no_temp_file() {
        let dir = scratch_dir("fail");
        let target = dir.join("out.wsprofile");
        std::fs::create_dir(&target).unwrap(); // 改名到「已存在的資料夾」一定失敗
        assert!(sample().write(&target).is_err());
        assert!(!dir.join("out.wsprofile.tmp").exists(), "失敗後不能留下含憑證的暫存檔");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn export_is_private_and_replaces_a_stale_temp_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("perm");
        let (path, tmp) = (dir.join("out.wsprofile"), dir.join("out.wsprofile.tmp"));
        // 殘留一個權限寬鬆的暫存檔（上次失敗，或別人預先放好的）。
        std::fs::write(&tmp, "old").unwrap();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).unwrap();
        sample().write(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!tmp.exists());
        assert_eq!(ProfileFile::read(&path).unwrap(), sample());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn export_does_not_follow_a_symlinked_temp_file() {
        let dir = scratch_dir("link");
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("out.wsprofile.tmp")).unwrap();
        sample().write(&dir.join("out.wsprofile")).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep", "不能寫到符號連結指向的檔案");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origins_are_deduplicated() {
        let o = origins(["https://a.example/1", "https://a.example:443/2", "http://a.example/", "about:blank"]);
        assert_eq!(o.into_iter().collect::<Vec<_>>(), ["http://a.example", "https://a.example"]);
    }

    #[test]
    fn alias_is_optional_in_files_and_length_checked() {
        let old: BookmarkEntry = serde_json::from_str(r#"{"name":"a","url":"https://a.com"}"#).unwrap();
        assert_eq!(old.alias, "");
        let file = |alias: &str| {
            let f = ProfileFile::new("p".into(), vec![BookmarkEntry { name: "a".into(), url: "https://a.com".into(), alias: alias.into() }]);
            ProfileFile::parse(&serde_json::to_string(&f).unwrap())
        };
        assert_eq!(file("gm").unwrap().bookmarks[0].alias, "gm");
        assert!(file("123456789").is_err());
    }
}
