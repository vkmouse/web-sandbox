use serde::{Deserialize, Serialize};

/// Profile 有名稱，並且指向自己的瀏覽資料夾；每個 profile 有各自獨立的瀏覽資料。
///
/// `data_dir` 是建立時產生的 UUID，只是資料夾名稱，不含路徑。真正的位置是「`WEB_SANDBOX_WEBVIEWS_DIR` / data_dir」，
/// 由 `data_path` 組出來。它跟 `id`、`name` 完全無關，所以改名、重新編號都不會動到資料夾。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: u32,
    pub name: String,
    pub data_dir: String,
}

impl Profile {
    /// 建立新的 profile，同時配一個新的 UUID 資料夾名稱。
    pub fn new(id: u32, name: impl Into<String>) -> Profile {
        Profile { id, name: name.into(), data_dir: uuid::Uuid::new_v4().to_string() }
    }

    /// 瀏覽資料夾的實際路徑：`<webviews 資料夾>/<data_dir>`。
    pub fn data_path(&self, webviews_dir: &std::path::Path) -> std::path::PathBuf {
        webviews_dir.join(&self.data_dir)
    }
}

/// Bookmark 必須屬於一個 profile。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u32,
    pub name: String,
    pub url: String,
    pub profile_id: u32,
    /// 使用者填的別名，空字串代表沒填。
    #[serde(default)]
    pub alias: String,
}

/// 記憶體裡的一份資料（存放在 SQLite，見 `service/store.rs`）。`next_id` 是目前用過的最大 id，只增不減，刪除後的 id 不會被重複使用。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Data {
    pub next_id: u32,
    pub profiles: Vec<Profile>,
    pub bookmarks: Vec<Bookmark>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_data_is_empty() {
        let d = Data::default();
        assert_eq!(d.next_id, 0);
        assert!(d.profiles.is_empty() && d.bookmarks.is_empty());
    }

    #[test]
    fn data_round_trips_through_json() {
        let d = Data {
            next_id: 7,
            profiles: vec![Profile::new(1, "工作 🙂")],
            bookmarks: vec![Bookmark { id: 2, name: "Mail".into(), url: "https://a.example/".into(), profile_id: 1, alias: "m".into() }],
        };
        let back: Data = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn data_path_is_root_plus_uuid_and_independent_of_id_and_name() {
        let a = Profile::new(1, "Work");
        let b = Profile::new(1, "Work");
        assert!(uuid::Uuid::parse_str(&a.data_dir).is_ok());
        assert_ne!(a.data_dir, b.data_dir, "每個 profile 都有自己的資料夾");
        let root = std::path::Path::new("data");
        assert_eq!(a.data_path(root), root.join(&a.data_dir));
        let renamed = Profile { name: "Other".into(), id: 9, ..a.clone() };
        assert_eq!(renamed.data_path(root), a.data_path(root));
    }
}
