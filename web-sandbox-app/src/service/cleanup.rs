//! 刪除 profile 的瀏覽資料夾（webviews 資料夾下以 UUID 命名）。WebView2 在頁面關閉後還會鎖住檔案一下子，
//! 所以先留下記號檔 `<uuid>.delete`。記號留到下次啟動：引擎可能在刪除後又把資料夾建回來，屆時再清一次。
//! 只處理名稱是合法 UUID 的項目，其他檔案與資料夾一律不碰。
use std::path::{Path, PathBuf};
use std::time::Duration;

const RETRIES: u32 = 20;
const RETRY_DELAY: Duration = Duration::from_millis(500);
const MARKER_EXT: &str = ".delete";

fn is_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok()
}

fn dir_of(root: &Path, data_dir: &str) -> PathBuf {
    root.join(data_dir)
}

fn marker_of(root: &Path, data_dir: &str) -> PathBuf {
    root.join(format!("{data_dir}{MARKER_EXT}"))
}

/// 刪一次；成功（或本來就沒有資料夾）回傳 true。
fn try_delete(root: &Path, data_dir: &str) -> bool {
    match std::fs::remove_dir_all(dir_of(root, data_dir)) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// 在背景刪除，失敗就重試，不卡住介面。
pub fn delete_profile_dir(root: &Path, data_dir: &str) {
    if !is_uuid(data_dir) {
        return eprintln!("[cleanup] 資料夾名稱不是 UUID，不刪除：{data_dir}");
    }
    if let Err(e) = std::fs::write(marker_of(root, data_dir), "") {
        eprintln!("[cleanup] 無法寫入刪除記號: {e}");
    }
    let (root, data_dir) = (root.to_path_buf(), data_dir.to_string());
    std::thread::spawn(move || {
        for _ in 0..RETRIES {
            if try_delete(&root, &data_dir) {
                return;
            }
            std::thread::sleep(RETRY_DELAY);
        }
        eprintln!("[cleanup] {data_dir} 暫時刪不掉，下次啟動再試");
    });
}

/// 啟動時（任何 WebView 建立前）補刪上次沒刪成的。`in_use` 的資料夾只移除記號、不刪資料
/// （資料庫壞掉重建後，名稱仍可能被使用中的 profile 指到）。
pub fn sweep(root: &Path, in_use: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(data_dir) = name.to_str().and_then(|n| n.strip_suffix(MARKER_EXT)).filter(|d| is_uuid(d)) else { continue };
        // 刪不掉就保留記號，下次再試。
        if in_use(data_dir) || try_delete(root, data_dir) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    #[test]
    fn sweep_deletes_only_marked_dirs_that_are_not_in_use() {
        let root = std::env::temp_dir().join(format!("ws-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in [A, B, C] {
            std::fs::create_dir_all(dir_of(&root, d).join("sub")).unwrap();
        }
        std::fs::write(marker_of(&root, A), "").unwrap();
        std::fs::write(marker_of(&root, B), "").unwrap();
        sweep(&root, |d| d == B);
        assert!(!dir_of(&root, A).exists() && !marker_of(&root, A).exists());
        assert!(dir_of(&root, B).exists() && !marker_of(&root, B).exists(), "使用中的不刪");
        assert!(dir_of(&root, C).exists(), "沒有記號的不刪");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sweep_ignores_markers_whose_name_is_not_a_uuid() {
        let root = std::env::temp_dir().join(format!("ws-cleanup-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::write(root.join("keep.delete"), "").unwrap();
        sweep(&root, |_| false);
        assert!(root.join("keep").exists() && root.join("keep.delete").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
