//! `browser_navigate` 的網址檢查：只准 http、https；沒寫協定時補上（localhost 用 http，其他用 https）。
use url::Url;

pub fn normalize(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("url 不可以是空的".to_string());
    }
    let lower = s.to_ascii_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        s.to_string()
    } else if has_explicit_scheme(s) || ["javascript:", "data:", "file:", "about:", "mailto:", "blob:"].iter().any(|p| lower.starts_with(p)) {
        return Err(format!("只能開 http 或 https 網址，收到 {s}"));
    } else {
        let host = lower.split(['/', ':', '?', '#']).next().unwrap_or("");
        let scheme = if host == "localhost" || host == "127.0.0.1" || lower.starts_with("[::1]") { "http" } else { "https" };
        format!("{scheme}://{s}")
    };
    let url = Url::parse(&full).map_err(|e| format!("網址格式不對：{s}（{e}）"))?;
    if url.host_str().is_none() {
        return Err(format!("網址缺少主機名稱：{s}"));
    }
    Ok(url.to_string())
}

/// 開頭是不是 `協定://`（協定只含字母、數字、`+`、`-`、`.`，且以字母開頭）。
/// 只看第一個 `://` 之前的部分，所以 `example.com/?next=https://a.b` 這種「查詢字串裡有網址」的無協定網址不算。
fn has_explicit_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once("://") else { return false };
    scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_missing_scheme() {
        assert_eq!(normalize("example.com").unwrap(), "https://example.com/");
        assert_eq!(normalize("localhost:8080/a").unwrap(), "http://localhost:8080/a");
        assert_eq!(normalize("127.0.0.1").unwrap(), "http://127.0.0.1/");
        assert_eq!(normalize(" HTTP://a.com/x ").unwrap(), "http://a.com/x");
    }

    #[test]
    fn a_url_inside_the_query_does_not_count_as_a_scheme() {
        assert_eq!(normalize("example.com/?next=https://a.b").unwrap(), "https://example.com/?next=https://a.b");
        assert_eq!(normalize("example.com/redirect#http://a.b/x").unwrap(), "https://example.com/redirect#http://a.b/x");
        assert_eq!(normalize("localhost:3000/?u=ftp://x").unwrap(), "http://localhost:3000/?u=ftp://x");
        assert_eq!(normalize("example.com:8080/a?b=c://d").unwrap(), "https://example.com:8080/a?b=c://d");
    }

    #[test]
    fn rejects_other_schemes() {
        for bad in [
            "",
            "javascript:alert(1)",
            "JavaScript:1",
            "file:///etc/passwd",
            "data:text/html,x",
            "app://localhost/index.html",
            "about:blank",
            "ftp://a.com",
            "http://",
            // 有協定就不補 https，即使後面的查詢字串裡有 http 網址。
            "ftp://a.com/?u=https://b.c",
            "view-source+x://a.com",
        ] {
            assert!(normalize(bad).is_err(), "{bad}");
        }
    }
}
