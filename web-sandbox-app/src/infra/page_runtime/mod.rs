//! 組出要在頁面執行的腳本，以及解讀回傳值。
use serde_json::Value;

const RUNTIME: &str = include_str!("runtime.js");

/// 呼叫 runtime 的某個函式。參數以 JSON 嵌入，回傳值固定是 `{"ok":bool,"text":string}` 的 JSON 字串。
pub fn call(func: &str, args: Value) -> String {
    format!(
        "{RUNTIME}\n(()=>{{try{{return JSON.stringify({{ok:true,text:String(window.__wsAuto.{func}({args}))}})}}catch(e){{return JSON.stringify({{ok:false,text:String(e&&e.message||e)}})}}}})()"
    )
}

/// `evaluate_script_with_callback` 給的是「回傳值的 JSON」，回傳值本身又是 JSON 字串，所以解兩層。
pub fn parse(raw: &str) -> Result<String, String> {
    let fail = || "頁面沒有回傳結果（可能正在換頁，或網站擋掉了腳本）。".to_string();
    let inner: String = serde_json::from_str(raw).map_err(|_| fail())?;
    let v: Value = serde_json::from_str(&inner).map_err(|_| fail())?;
    let text = v["text"].as_str().ok_or_else(fail)?.to_string();
    if v["ok"] == true {
        Ok(text)
    } else {
        Err(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_double_encoded_result() {
        let raw = |v: &str| serde_json::to_string(v).unwrap();
        assert_eq!(parse(&raw(r#"{"ok":true,"text":"嗨"}"#)), Ok("嗨".to_string()));
        assert_eq!(parse(&raw(r#"{"ok":false,"text":"壞了"}"#)), Err("壞了".to_string()));
        assert!(parse("").is_err());
        assert!(parse("null").is_err());
    }
}
