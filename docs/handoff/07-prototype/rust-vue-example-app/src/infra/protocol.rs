use include_dir::{include_dir, Dir};
use std::borrow::Cow;
use wry::http::{Request, Response, StatusCode};
use wry::WebViewId;

/// 前端 build 完的 `dist/` 資料夾在編譯期被打包進執行檔。路徑是相對
/// `Cargo.toml` 所在位置往上一層找手足資料夾，所以一定要先產生
/// `dist/`，Rust 才編得過。
static WEB_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../rust-vue-example-ui/dist");

fn mime_type_for(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".json") {
        "application/json; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else {
        "application/octet-stream"
    }
}

/// shell webview 的 custom protocol handler。
///
/// 平台提醒：在 Windows 上，註冊的 scheme 名稱（例如 "app"）實際對應到
/// `http://app.localhost/...` 這個網址格式，不是 `app://localhost/...`。
/// 這裡只取 path 部分，跟 scheme/host 怎麼組合無關，所以不受影響。
///
/// 這裡用「path 去掉開頭斜線當 key」的方式在 dist/ 裡查找檔案，所以資源
/// 路徑必須是相對路徑，用絕對路徑會查不到對應的檔案。
pub fn shell_protocol_handler(
    _id: WebViewId,
    request: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path();
    let rel_path = path.trim_start_matches('/');
    let rel_path = if rel_path.is_empty() {
        "index.html"
    } else {
        rel_path
    };

    match WEB_DIR.get_file(rel_path) {
        Some(file) => {
            let mime = mime_type_for(rel_path);
            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", mime)
                .header("Access-Control-Allow-Origin", "*")
                .body(Cow::Borrowed(file.contents()))
                .unwrap_or_else(|_| {
                    Response::builder()
                        .status(StatusCode::INTERNAL_SERVER_ERROR)
                        .body(Cow::Borrowed(&b""[..]))
                        .unwrap()
                })
        }
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Cow::Borrowed(&b"404 Not Found"[..]))
            .unwrap(),
    }
}
