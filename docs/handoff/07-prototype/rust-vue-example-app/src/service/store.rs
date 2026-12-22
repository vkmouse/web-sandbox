//! profiles 與 bookmarks 的儲存與驗證。驗證規則只在這裡實作一份，前端只做提示。
use crate::domain::models::{Bookmark, Data, Profile};
use crate::infra::fixture;
use std::path::PathBuf;

pub struct Store {
    path: PathBuf,
    pub data: Data,
}

fn seed() -> Data {
    let u = |who: &str, page: &str| format!("http://127.0.0.1:{}/?who={who}&page={page}", fixture::PORT);
    let p = |id: u32, name: &str| Profile { id, name: name.into() };
    let b = |id: u32, name: &str, url: String, profile_id: u32| Bookmark { id, name: name.into(), url, profile_id };
    Data {
        next_id: 20,
        profiles: vec![p(1, "Work"), p(2, "Personal"), p(3, "Test"), p(4, "Shop")],
        bookmarks: vec![
            b(10, "Mail", u("Work", "Mail"), 1),
            b(11, "Calendar", u("Work", "Calendar"), 1),
            b(12, "Video", u("Personal", "Video"), 2),
            b(13, "Docs", u("Personal", "Docs"), 2),
            b(14, "Dashboard", u("Test", "Dashboard"), 3),
            b(15, "Cart", u("Shop", "Cart"), 4),
        ],
    }
}

fn check_name(s: &str, what: &str) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        Err(format!("{what}名稱不能空白"))
    } else if t.chars().count() > 40 {
        Err(format!("{what}名稱最長 40 字"))
    } else {
        Ok(t.to_string())
    }
}

fn check_url(s: &str) -> Result<String, String> {
    let t = s.trim();
    match url::Url::parse(t) {
        Ok(u) if (u.scheme() == "http" || u.scheme() == "https") && u.host_str().is_some() => Ok(t.to_string()),
        _ => Err("網址格式不正確（需以 http:// 或 https:// 開頭）".into()),
    }
}

impl Store {
    pub fn load(path: PathBuf) -> Store {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(data) = serde_json::from_str::<Data>(&text) {
                return Store { path, data };
            }
        }
        let st = Store { path, data: seed() };
        st.save();
        st
    }

    fn save(&self) {
        match serde_json::to_string_pretty(&self.data) {
            Ok(s) => {
                if let Err(e) = std::fs::write(&self.path, s) {
                    eprintln!("[store] 寫檔失敗: {e}");
                }
            }
            Err(e) => eprintln!("[store] 序列化失敗: {e}"),
        }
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
        let name = check_name(name, "Profile ")?;
        if self.data.profiles.iter().any(|p| p.name.to_lowercase() == name.to_lowercase()) {
            return Err("已有同名的 profile".into());
        }
        let id = self.new_id();
        self.data.profiles.push(Profile { id, name });
        self.save();
        Ok(id)
    }

    /// 回傳連帶刪除的 bookmark 數量。
    pub fn delete_profile(&mut self, id: u32) -> Result<usize, String> {
        if self.profile(id).is_none() {
            return Err("profile 不存在".into());
        }
        let n = self.bookmark_count(id);
        self.data.bookmarks.retain(|b| b.profile_id != id);
        self.data.profiles.retain(|p| p.id != id);
        self.save();
        Ok(n)
    }

    pub fn save_bookmark(
        &mut self,
        id: Option<u32>,
        name: &str,
        url: &str,
        profile_id: Option<u32>,
    ) -> Result<u32, String> {
        let name = check_name(name, "Bookmark ")?;
        let url = check_url(url)?;
        let pid = profile_id.ok_or("請選擇所屬 profile")?;
        if self.profile(pid).is_none() {
            return Err("所選的 profile 不存在".into());
        }
        let dup = self.data.bookmarks.iter().any(|b| {
            b.profile_id == pid && b.name.to_lowercase() == name.to_lowercase() && Some(b.id) != id
        });
        if dup {
            return Err("這個 profile 下已有同名的 bookmark".into());
        }
        let out = match id {
            Some(id) => {
                let b = self.data.bookmarks.iter_mut().find(|b| b.id == id).ok_or("bookmark 不存在")?;
                b.name = name;
                b.url = url;
                b.profile_id = pid;
                id
            }
            None => {
                let id = self.new_id();
                self.data.bookmarks.push(Bookmark { id, name, url, profile_id: pid });
                id
            }
        };
        self.save();
        Ok(out)
    }

    pub fn delete_bookmark(&mut self, id: u32) -> Result<(), String> {
        if self.bookmark(id).is_none() {
            return Err("bookmark 不存在".into());
        }
        self.data.bookmarks.retain(|b| b.id != id);
        self.save();
        Ok(())
    }
}
