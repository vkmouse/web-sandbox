use include_dir::{include_dir, Dir};
use std::borrow::Cow;
use wry::http::{Request, Response, StatusCode};
use wry::WebViewId;

/// 前端 build 完的 `dist/` 資料夾在編譯期被打包進執行檔。路徑是相對
/// `Cargo.toml` 所在位置往上一層找手足資料夾，所以一定要先產生
/// `dist/`，Rust 才編得過。
static WEB_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../web-sandbox-ui/dist");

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

#[cfg(test)]
mod tests {
    use super::*;
    use wry::http::Request;

    fn get(path: &str) -> Response<Cow<'static, [u8]>> {
        let req = Request::builder()
            .uri(format!("http://app.localhost{path}"))
            .body(Vec::new())
            .unwrap();
        shell_protocol_handler("", req)
    }

    fn content_type(res: &Response<Cow<'static, [u8]>>) -> String {
        res.headers()
            .get("Content-Type")
            .map(|v| v.to_str().unwrap().to_string())
            .unwrap_or_default()
    }

    #[test]
    fn mime_types_by_extension() {
        assert_eq!(mime_type_for("index.html"), "text/html; charset=utf-8");
        assert_eq!(mime_type_for("a/b.js"), "text/javascript; charset=utf-8");
        assert_eq!(mime_type_for("a.css"), "text/css; charset=utf-8");
        assert_eq!(mime_type_for("a.json"), "application/json; charset=utf-8");
        assert_eq!(mime_type_for("a.svg"), "image/svg+xml");
        assert_eq!(mime_type_for("a.png"), "image/png");
        assert_eq!(mime_type_for("favicon.ico"), "image/x-icon");
        assert_eq!(mime_type_for("a.wasm"), "application/octet-stream");
        assert_eq!(mime_type_for("noext"), "application/octet-stream");
    }

    #[test]
    fn root_serves_index_html() {
        let res = get("/");
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(content_type(&res), "text/html; charset=utf-8");
        let body = String::from_utf8_lossy(res.body());
        assert!(body.contains("<div id=\"app\">"), "index.html 應該有掛載點");
    }

    #[test]
    fn index_html_path_matches_root() {
        let a = get("/");
        let b = get("/index.html");
        assert_eq!(b.status(), StatusCode::OK);
        assert_eq!(a.body().as_ref(), b.body().as_ref());
    }

    #[test]
    fn serves_built_assets_with_correct_mime() {
        let assets = WEB_DIR.get_dir("assets").expect("dist/assets 必須存在");
        let js = assets
            .files()
            .find(|f| f.path().extension().is_some_and(|e| e == "js"))
            .expect("至少一個 js");
        let css = assets
            .files()
            .find(|f| f.path().extension().is_some_and(|e| e == "css"))
            .expect("至少一個 css");

        let res = get(&format!("/{}", js.path().display()));
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(content_type(&res), "text/javascript; charset=utf-8");
        assert_eq!(res.body().len(), js.contents().len());

        let res = get(&format!("/{}", css.path().display()));
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(content_type(&res), "text/css; charset=utf-8");
    }

    #[test]
    fn unknown_path_is_404() {
        let res = get("/nope.js");
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert_eq!(res.body().as_ref(), b"404 Not Found");
    }

    #[test]
    fn path_traversal_is_not_served() {
        for p in ["/../Cargo.toml", "/..%2FCargo.toml", "/assets/../../Cargo.toml", "/Cargo.toml"] {
            let res = get(p);
            assert_eq!(res.status(), StatusCode::NOT_FOUND, "path = {p}");
        }
    }

    #[test]
    fn query_string_is_ignored() {
        let res = get("/index.html?x=1");
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[test]
    fn ok_responses_carry_cors_header() {
        let res = get("/");
        assert_eq!(res.headers().get("Access-Control-Allow-Origin").unwrap(), "*");
    }
}
