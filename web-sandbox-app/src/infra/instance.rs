//! 單一實例：鎖住瀏覽資料夾裡的一個檔案，程式結束（含當掉）時作業系統會自動放開。
use std::fs::{File, OpenOptions};
use std::path::Path;

pub fn lock(dir: &Path) -> Result<File, String> {
    let path = dir.join(".lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("無法開啟 {}：{e}", path.display()))?;
    file.try_lock().map_err(|_| {
        format!(
            "另一個 web-sandbox 正在使用 {}（可能是 MCP client 啟動的那個）。請先關掉它。",
            dir.display()
        )
    })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_lock_on_the_same_folder_fails() {
        let dir = std::env::temp_dir().join(format!("ws-lock-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = lock(&dir).unwrap();
        assert!(lock(&dir).is_err());
        drop(first);
        assert!(lock(&dir).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
