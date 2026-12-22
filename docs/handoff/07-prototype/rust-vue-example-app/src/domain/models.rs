use serde::{Deserialize, Serialize};

/// Profile 只有名稱；每個 profile 只有一個頁面，有各自獨立的瀏覽資料。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: u32,
    pub name: String,
}

/// Bookmark 必須屬於一個 profile。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u32,
    pub name: String,
    pub url: String,
    pub profile_id: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Data {
    pub next_id: u32,
    pub profiles: Vec<Profile>,
    pub bookmarks: Vec<Bookmark>,
}
