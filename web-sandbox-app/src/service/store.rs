//! profiles 與 bookmarks 的儲存與驗證。驗證規則只在這裡實作一份，前端只做提示。
//!
//! 資料存在 SQLite（路徑由環境變數 `WEB_SANDBOX_DB_PATH` 指定）。`Store::data` 是記憶體裡的一份複本，
//! 供畫面與 `Workspace` 讀取；每次新增、修改、刪除都先寫進資料庫，成功才更新複本，所以兩邊不會不一致。
use crate::domain::models::{Bookmark, Data, Profile};
use rusqlite::{params, Connection, ErrorCode};
use std::path::{Path, PathBuf};

pub const NAME_MAX_CHARS: usize = 40;

/// 資料表。`profile_id` 有外鍵，所以刪 profile 前要先刪它底下的 bookmark（見 `delete_profile`）。
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS profiles (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL,
    data_dir    TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE IF NOT EXISTS bookmarks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL,
    url         TEXT NOT NULL,
    profile_id  INTEGER NOT NULL REFERENCES profiles(id),
    created_at  TEXT NOT NULL DEFAULT (datetime('now'))
);
";

pub struct Store {
    /// None 是測試用的純記憶體版本。
    conn: Option<Connection>,
    pub data: Data,
}

/// 第一次啟動（資料庫還是空的）時的資料：一個 profile，沒有 bookmark。
pub fn default_data() -> Data {
    Data { next_id: 1, profiles: vec![Profile::new(1, "Default")], bookmarks: vec![] }
}

pub fn check_name(s: &str, what: &str) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        Err(format!("{what} 名稱不能空白"))
    } else if t.chars().count() > NAME_MAX_CHARS {
        Err(format!("{what} 名稱最長 {NAME_MAX_CHARS} 字"))
    } else {
        Ok(t.to_string())
    }
}

/// 網址必須是帶主機的 http／https。
pub fn check_url(s: &str) -> Result<String, String> {
    let t = s.trim();
    match url::Url::parse(t) {
        Ok(u) if (u.scheme() == "http" || u.scheme() == "https") && u.host_str().is_some() => Ok(t.to_string()),
        _ => Err("網址格式不正確（需以 http:// 或 https:// 開頭）".into()),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// 壞掉的資料庫檔改名後的位置：原檔名加上 `.corrupt`。
fn corrupt_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".corrupt");
    PathBuf::from(name)
}

/// 檔案不是資料庫、或內容已損毀（其他錯誤，例如權限不足，改名也解決不了，不算在內）。
fn is_corrupt(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt))
}

fn count(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
}

/// 打開資料庫、建立資料表，並把資料讀進記憶體。第一次使用（空資料庫）時寫入 `seed`。
fn open(path: &Path, seed: &Data) -> rusqlite::Result<Store> {
    let mut conn = Connection::open(path)?;
    // SQLite 預設不檢查外鍵，要每個連線自己開。
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.execute_batch(SCHEMA)?;

    // user_version 當作「已初始化」的記號：之後就算使用者把 profile 全刪光，也不會再塞回預設資料。
    // 已經有資料的資料庫（例如自己建好的）只補記號，不動內容。
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let mut seeded = false;
    if version == 0 {
        if count(&conn, "profiles")? == 0 && count(&conn, "bookmarks")? == 0 {
            let tx = conn.transaction()?;
            for p in &seed.profiles {
                tx.execute("INSERT INTO profiles (id, name, data_dir) VALUES (?1, ?2, ?3)", params![p.id, p.name, p.data_dir])?;
            }
            for b in &seed.bookmarks {
                tx.execute("INSERT INTO bookmarks (id, name, url, profile_id) VALUES (?1, ?2, ?3, ?4)", params![b.id, b.name, b.url, b.profile_id])?;
            }
            tx.commit()?;
            seeded = true;
        }
        conn.pragma_update(None, "user_version", 1)?;
    }

    let profiles = conn
        .prepare("SELECT id, name, data_dir FROM profiles ORDER BY id")?
        .query_map([], |r| Ok(Profile { id: r.get(0)?, name: r.get(1)?, data_dir: r.get(2)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let bookmarks = conn
        .prepare("SELECT id, name, url, profile_id FROM bookmarks ORDER BY id")?
        .query_map([], |r| Ok(Bookmark { id: r.get(0)?, name: r.get(1)?, url: r.get(2)?, profile_id: r.get(3)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    // next_id 是「目前用過的最大 id」。sqlite_sequence 記得刪掉的列，所以刪除後的 id 也不會被重複使用。
    let seq: u32 = conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM sqlite_sequence", [], |r| r.get(0))?;
    let max_id = profiles.iter().map(|p| p.id).chain(bookmarks.iter().map(|b| b.id)).max().unwrap_or(0);
    let mut next_id = seq.max(max_id);
    if seeded {
        next_id = next_id.max(seed.next_id);
    }
    Ok(Store { conn: Some(conn), data: Data { next_id, profiles, bookmarks } })
}

impl Store {
    /// 打開資料庫；不存在就建立並寫入 seed。檔案存在但壞掉時，先改名備份再重建，不直接覆蓋。
    /// 其他打不開的原因（權限、磁碟）無法靠重建解決，直接結束程式並說明原因。
    pub fn load(path: PathBuf, seed: Data) -> Store {
        match open(&path, &seed) {
            Ok(store) => store,
            Err(e) if is_corrupt(&e) => {
                let backup = corrupt_path(&path);
                eprintln!("[store] 資料庫無法讀取（{e}），已備份為 {}", backup.display());
                let _ = std::fs::rename(&path, &backup);
                open(&path, &seed).unwrap_or_else(|e| panic!("無法建立資料庫 {}：{e}", path.display()))
            }
            Err(e) => panic!("無法開啟資料庫 {}：{e}", path.display()),
        }
    }

    /// 不連資料庫的版本（測試用）。
    #[cfg(test)]
    pub fn in_memory(data: Data) -> Store {
        Store { conn: None, data }
    }

    /// 在資料庫執行寫入。沒有連線（測試用的記憶體版本）時什麼都不做。
    fn write(&mut self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<()>) -> Result<(), String> {
        let Some(conn) = self.conn.as_mut() else { return Ok(()) };
        f(conn).map_err(|e| {
            eprintln!("[store] 寫入失敗: {e}");
            format!("無法儲存：{e}")
        })
    }

    fn new_id(&mut self) -> u32 {
        self.data.next_id += 1;
        self.data.next_id
    }

    pub fn profile(&self, id: u32) -> Option<&Profile> {
        self.data.profiles.iter().find(|p| p.id == id)
    }

    pub fn bookmark(&self, id: u32) -> Option<&Bookmark> {
        self.data.bookmarks.iter().find(|b| b.id == id)
    }

    pub fn bookmark_count(&self, profile_id: u32) -> usize {
        self.data.bookmarks.iter().filter(|b| b.profile_id == profile_id).count()
    }

    pub fn add_profile(&mut self, name: &str) -> Result<u32, String> {
        let name = check_name(name, "Profile")?;
        if self.data.profiles.iter().any(|p| same(&p.name, &name)) {
            return Err("已有同名的 profile".into());
        }
        let id = self.new_id();
        let profile = Profile::new(id, name);
        self.write(|c| {
            c.execute("INSERT INTO profiles (id, name, data_dir) VALUES (?1, ?2, ?3)", params![profile.id, profile.name, profile.data_dir])?;
            Ok(())
        })?;
        self.data.profiles.push(profile);
        Ok(id)
    }

    pub fn rename_profile(&mut self, id: u32, name: &str) -> Result<(), String> {
        let name = check_name(name, "Profile")?;
        if self.profile(id).is_none() {
            return Err("profile 不存在".into());
        }
        if self.data.profiles.iter().any(|p| p.id != id && same(&p.name, &name)) {
            return Err("已有同名的 profile".into());
        }
        self.write(|c| {
            c.execute("UPDATE profiles SET name = ?1 WHERE id = ?2", params![name, id])?;
            Ok(())
        })?;
        if let Some(p) = self.data.profiles.iter_mut().find(|p| p.id == id) {
            p.name = name;
        }
        Ok(())
    }

    /// 匯入：一律建立新的 profile，不覆蓋既有資料；同名時加上序號。內容需已驗證過。
    /// profile 與它的 bookmark 在同一個交易裡寫入，要嘛全進、要嘛全不進。
    pub fn import_profile(&mut self, name: &str, bookmarks: &[(String, String)]) -> Result<(u32, String), String> {
        let mut unique = name.to_string();
        let mut n = 2;
        while self.data.profiles.iter().any(|p| same(&p.name, &unique)) {
            let suffix = format!(" ({n})");
            let keep = NAME_MAX_CHARS - suffix.chars().count();
            unique = name.chars().take(keep).collect::<String>() + &suffix;
            n += 1;
        }
        // 先在複本上算好，寫入成功才換上去；失敗時 next_id 也要退回，避免留下空號。
        let last_id = self.data.next_id;
        let profile = Profile::new(self.new_id(), unique.clone());
        let marks: Vec<Bookmark> = bookmarks
            .iter()
            .map(|(name, url)| Bookmark { id: self.new_id(), name: name.clone(), url: url.clone(), profile_id: profile.id })
            .collect();
        let written = self.write(|c| {
            let tx = c.transaction()?;
            tx.execute("INSERT INTO profiles (id, name, data_dir) VALUES (?1, ?2, ?3)", params![profile.id, profile.name, profile.data_dir])?;
            for b in &marks {
                tx.execute("INSERT INTO bookmarks (id, name, url, profile_id) VALUES (?1, ?2, ?3, ?4)", params![b.id, b.name, b.url, b.profile_id])?;
            }
            tx.commit()
        });
        if let Err(e) = written {
            self.data.next_id = last_id;
            return Err(e);
        }
        let id = profile.id;
        self.data.profiles.push(profile);
        self.data.bookmarks.extend(marks);
        Ok((id, unique))
    }

    /// 連同底下的 bookmark 一併刪除，回傳刪掉的 bookmark 數量。
    pub fn delete_profile(&mut self, id: u32) -> Result<usize, String> {
        if self.profile(id).is_none() {
            return Err("profile 不存在".into());
        }
        let n = self.bookmark_count(id);
        self.write(|c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM bookmarks WHERE profile_id = ?1", params![id])?;
            tx.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
            tx.commit()
        })?;
        self.data.bookmarks.retain(|b| b.profile_id != id);
        self.data.profiles.retain(|p| p.id != id);
        Ok(n)
    }

    /// `id` 為 None 是新增，Some 是修改（可改所屬 profile）。
    pub fn save_bookmark(&mut self, id: Option<u32>, name: &str, url: &str, profile_id: Option<u32>) -> Result<u32, String> {
        let name = check_name(name, "Bookmark")?;
        let url = check_url(url)?;
        let pid = profile_id.ok_or("請選擇所屬 profile")?;
        if self.profile(pid).is_none() {
            return Err("所選的 profile 不存在".into());
        }
        if self.data.bookmarks.iter().any(|b| b.profile_id == pid && same(&b.name, &name) && Some(b.id) != id) {
            return Err("這個 profile 下已有同名的 bookmark".into());
        }
        match id {
            Some(id) => {
                if self.bookmark(id).is_none() {
                    return Err("bookmark 不存在".into());
                }
                self.write(|c| {
                    c.execute("UPDATE bookmarks SET name = ?1, url = ?2, profile_id = ?3 WHERE id = ?4", params![name, url, pid, id])?;
                    Ok(())
                })?;
                if let Some(b) = self.data.bookmarks.iter_mut().find(|b| b.id == id) {
                    b.name = name;
                    b.url = url;
                    b.profile_id = pid;
                }
                Ok(id)
            }
            None => {
                let id = self.new_id();
                let bookmark = Bookmark { id, name, url, profile_id: pid };
                self.write(|c| {
                    c.execute("INSERT INTO bookmarks (id, name, url, profile_id) VALUES (?1, ?2, ?3, ?4)", params![bookmark.id, bookmark.name, bookmark.url, bookmark.profile_id])?;
                    Ok(())
                })?;
                self.data.bookmarks.push(bookmark);
                Ok(id)
            }
        }
    }

    pub fn delete_bookmark(&mut self, id: u32) -> Result<(), String> {
        if self.bookmark(id).is_none() {
            return Err("bookmark 不存在".into());
        }
        self.write(|c| {
            c.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        self.data.bookmarks.retain(|b| b.id != id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Store {
        let mut s = Store::in_memory(Data { next_id: 10, ..Data::default() });
        s.data.profiles = vec![Profile::new(1, "Work"), Profile::new(2, "Personal")];
        s.save_bookmark(None, "Mail", "https://mail.example.com/", Some(1)).unwrap();
        s
    }

    fn temp_file(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("web-sandbox-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("web-sandbox.sqlite3")
    }

    // ---- 名稱 ----

    #[test]
    fn name_cannot_be_blank_or_whitespace() {
        assert!(check_name("", "X").is_err());
        assert!(check_name("   \t", "X").is_err());
        assert_eq!(check_name("  Work  ", "X").unwrap(), "Work");
    }

    #[test]
    fn name_length_limit_counts_characters_not_bytes() {
        assert!(check_name(&"中".repeat(NAME_MAX_CHARS), "X").is_ok());
        assert!(check_name(&"中".repeat(NAME_MAX_CHARS + 1), "X").is_err());
    }

    // ---- 網址 ----

    #[test]
    fn url_accepts_http_and_https_with_host() {
        for u in ["http://a.com", "https://a.com/x?y=1#z", "http://127.0.0.1:8080/", "  https://a.com  "] {
            assert!(check_url(u).is_ok(), "{u}");
        }
    }

    #[test]
    fn url_with_extra_slashes_is_accepted_because_the_url_standard_normalizes_it() {
        // `https:///x` 依標準會被解析成 `https://x/`，webview 也一樣處理，所以不算格式錯誤。
        assert!(check_url("https:///x").is_ok());
    }

    #[test]
    fn url_rejects_bad_formats() {
        for u in ["", "a.com", "example.com/path", "ftp://a.com", "file:///etc/passwd", "javascript:alert(1)", "http://", "https://?q=1", "not a url", "about:blank"] {
            assert!(check_url(u).is_err(), "{u}");
        }
    }

    // ---- profile ----

    #[test]
    fn add_profile_validates_and_rejects_duplicates_ignoring_case() {
        let mut s = sample();
        assert!(s.add_profile("  ").is_err());
        assert!(s.add_profile("work").is_err());
        assert!(s.add_profile("WORK ").is_err());
        let id = s.add_profile("Shop").unwrap();
        assert_eq!(s.profile(id).unwrap().name, "Shop");
    }

    #[test]
    fn ids_are_never_reused_after_delete() {
        let mut s = sample();
        let a = s.add_profile("A").unwrap();
        s.delete_profile(a).unwrap();
        let b = s.add_profile("B").unwrap();
        assert!(b > a);
    }

    #[test]
    fn rename_profile_rules() {
        let mut s = sample();
        assert!(s.rename_profile(1, "").is_err());
        assert!(s.rename_profile(1, "personal").is_err(), "不可和別的 profile 同名");
        assert!(s.rename_profile(99, "X").is_err());
        assert!(s.rename_profile(1, "work").is_ok(), "只改大小寫（和自己同名）要允許");
        assert_eq!(s.profile(1).unwrap().name, "work");
        assert!(s.rename_profile(1, "Office").is_ok());
        assert_eq!(s.profile(1).unwrap().name, "Office");
    }

    #[test]
    fn delete_profile_removes_its_bookmarks_and_reports_count() {
        let mut s = sample();
        s.save_bookmark(None, "Docs", "https://docs.example.com", Some(1)).unwrap();
        s.save_bookmark(None, "Video", "https://v.example.com", Some(2)).unwrap();
        assert_eq!(s.bookmark_count(1), 2);
        assert_eq!(s.delete_profile(1).unwrap(), 2);
        assert!(s.profile(1).is_none());
        assert_eq!(s.data.bookmarks.len(), 1);
        assert_eq!(s.data.bookmarks[0].profile_id, 2);
        assert!(s.delete_profile(1).is_err());
    }

    #[test]
    fn import_adds_a_new_profile_and_never_overwrites() {
        let mut s = sample();
        let marks = [("Mail".to_string(), "https://m.example/".to_string())];
        let (id, name) = s.import_profile("work", &marks).unwrap();
        assert_eq!(name, "work (2)");
        assert_eq!(s.bookmark_count(id), 1);
        assert_eq!(s.bookmark_count(1), 1);
        let long = "中".repeat(NAME_MAX_CHARS);
        s.import_profile(&long, &[]).unwrap();
        assert_eq!(s.import_profile(&long, &[]).unwrap().1.chars().count(), NAME_MAX_CHARS);
    }

    // ---- bookmark ----

    #[test]
    fn save_bookmark_requires_existing_profile() {
        let mut s = sample();
        assert!(s.save_bookmark(None, "A", "https://a.com", None).is_err());
        assert!(s.save_bookmark(None, "A", "https://a.com", Some(99)).is_err());
    }

    #[test]
    fn save_bookmark_checks_name_and_url_before_anything_else_is_stored() {
        let mut s = sample();
        let before = s.data.bookmarks.len();
        assert!(s.save_bookmark(None, "", "https://a.com", Some(1)).is_err());
        assert!(s.save_bookmark(None, "A", "a.com", Some(1)).is_err());
        assert_eq!(s.data.bookmarks.len(), before);
    }

    #[test]
    fn bookmark_names_unique_within_profile_only() {
        let mut s = sample();
        assert!(s.save_bookmark(None, "mail", "https://x.com", Some(1)).is_err());
        assert!(s.save_bookmark(None, "Mail", "https://x.com", Some(2)).is_ok(), "不同 profile 可以同名");
    }

    #[test]
    fn editing_keeps_own_name_but_cannot_take_a_siblings() {
        let mut s = sample();
        let docs = s.save_bookmark(None, "Docs", "https://d.com", Some(1)).unwrap();
        assert!(s.save_bookmark(Some(s.data.bookmarks[0].id), "Mail", "https://m2.com", Some(1)).is_ok());
        assert!(s.save_bookmark(Some(docs), "mail", "https://d.com", Some(1)).is_err());
    }

    #[test]
    fn edit_can_move_bookmark_to_another_profile() {
        let mut s = sample();
        let id = s.data.bookmarks[0].id;
        s.save_bookmark(Some(id), "Mail", "https://mail.example.com/", Some(2)).unwrap();
        assert_eq!(s.bookmark(id).unwrap().profile_id, 2);
        assert_eq!(s.bookmark_count(1), 0);
    }

    #[test]
    fn edit_missing_bookmark_fails_without_creating_one() {
        let mut s = sample();
        let n = s.data.bookmarks.len();
        assert!(s.save_bookmark(Some(999), "X", "https://x.com", Some(1)).is_err());
        assert_eq!(s.data.bookmarks.len(), n);
    }

    #[test]
    fn delete_bookmark_only_removes_that_one() {
        let mut s = sample();
        let other = s.save_bookmark(None, "Docs", "https://d.com", Some(1)).unwrap();
        let mail = s.data.bookmarks[0].id;
        s.delete_bookmark(mail).unwrap();
        assert!(s.bookmark(mail).is_none() && s.bookmark(other).is_some());
        assert!(s.delete_bookmark(mail).is_err());
    }

    // ---- 檔案 ----

    #[test]
    fn data_survives_reload() {
        let path = temp_file("reload");
        let mut s = Store::load(path.clone(), default_data());
        let pid = s.add_profile("Work").unwrap();
        s.save_bookmark(None, "Mail", "https://m.com", Some(pid)).unwrap();
        let again = Store::load(path, Data::default());
        assert_eq!(again.data, s.data);
        assert_eq!(again.data.profiles.len(), 2);
    }

    #[test]
    fn first_run_writes_the_seed() {
        let path = temp_file("seed");
        let s = Store::load(path.clone(), default_data());
        assert_eq!(s.data.profiles[0].name, "Default");
        assert!(path.exists());
    }

    #[test]
    fn corrupt_file_is_backed_up_not_overwritten_silently() {
        let path = temp_file("corrupt");
        std::fs::write(&path, "{ not json").unwrap();
        let s = Store::load(path.clone(), default_data());
        assert_eq!(s.data.profiles.len(), 1);
        assert_eq!(s.data.profiles[0].name, "Default");
        assert_eq!(std::fs::read_to_string(corrupt_path(&path)).unwrap(), "{ not json");
    }

    // ---- SQLite ----

    fn count_rows(path: &Path, table: &str) -> i64 {
        count(&Connection::open(path).unwrap(), table).unwrap()
    }

    #[test]
    fn deleting_a_profile_removes_its_bookmarks_from_the_database_too() {
        let path = temp_file("cascade");
        let mut s = Store::load(path.clone(), default_data());
        let a = s.add_profile("A").unwrap();
        let b = s.add_profile("B").unwrap();
        s.save_bookmark(None, "x", "https://a.com", Some(a)).unwrap();
        s.save_bookmark(None, "y", "https://b.com", Some(b)).unwrap();
        assert_eq!(s.delete_profile(a).unwrap(), 1);
        assert_eq!(count_rows(&path, "profiles"), 2);
        assert_eq!(count_rows(&path, "bookmarks"), 1);
        let again = Store::load(path, Data::default());
        assert_eq!(again.data, s.data);
    }

    #[test]
    fn edits_and_renames_are_saved() {
        let path = temp_file("edit");
        let mut s = Store::load(path.clone(), default_data());
        let id = s.save_bookmark(None, "Mail", "https://m.com", Some(1)).unwrap();
        s.save_bookmark(Some(id), "Inbox", "https://m2.com", Some(1)).unwrap();
        s.rename_profile(1, "Office").unwrap();
        let again = Store::load(path, Data::default());
        assert_eq!(again.data.profiles[0].name, "Office");
        assert_eq!(again.bookmark(id).map(|b| (b.name.as_str(), b.url.as_str())), Some(("Inbox", "https://m2.com")));
    }

    #[test]
    fn ids_are_not_reused_after_delete_even_across_restarts() {
        let path = temp_file("ids");
        let mut s = Store::load(path.clone(), default_data());
        let a = s.add_profile("A").unwrap();
        s.delete_profile(a).unwrap();
        let mut again = Store::load(path, Data::default());
        assert!(again.add_profile("B").unwrap() > a);
    }

    #[test]
    fn emptying_the_database_does_not_bring_the_seed_back() {
        let path = temp_file("empty");
        let mut s = Store::load(path.clone(), default_data());
        s.delete_profile(1).unwrap();
        let again = Store::load(path, default_data());
        assert!(again.data.profiles.is_empty());
    }

    #[test]
    fn existing_database_with_rows_is_used_as_is_not_seeded() {
        let path = temp_file("existing");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute("INSERT INTO profiles (name, data_dir) VALUES ('Mine', 'abc')", []).unwrap();
        }
        let s = Store::load(path, default_data());
        assert_eq!(s.data.profiles.len(), 1);
        assert_eq!(s.data.profiles[0].name, "Mine");
        assert_eq!(s.data.next_id, 1);
    }

    #[test]
    fn import_writes_profile_and_bookmarks_together() {
        let path = temp_file("import");
        let mut s = Store::load(path.clone(), default_data());
        let marks = [("Mail".to_string(), "https://m.example/".to_string()), ("Docs".to_string(), "https://d.example/".to_string())];
        let (id, _) = s.import_profile("Imported", &marks).unwrap();
        assert_eq!(count_rows(&path, "bookmarks"), 2);
        assert_eq!(Store::load(path, Data::default()).data, s.data);
        assert_eq!(s.bookmark_count(id), 2);
    }

    #[test]
    fn failed_write_returns_an_error_and_changes_nothing_in_memory() {
        let path = temp_file("fail");
        let mut s = Store::load(path.clone(), default_data());
        // 從外面把資料表弄不見，模擬資料庫寫入失敗。
        Connection::open(&path).unwrap().execute_batch("DROP TABLE bookmarks").unwrap();
        let before = s.data.clone();
        assert!(s.save_bookmark(None, "Mail", "https://m.com", Some(1)).is_err());
        assert_eq!(s.data.profiles, before.profiles);
        assert!(s.data.bookmarks.is_empty(), "資料庫寫入失敗時，記憶體裡不能多出一筆");
    }
}
