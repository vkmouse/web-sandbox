//! `browser_press_key` 的按鍵名稱解析，例如 `Enter`、`Control+a`、`Shift+Tab`。

/// CDP 的修飾鍵位元。
pub const ALT: u8 = 1;
pub const CTRL: u8 = 2;
pub const META: u8 = 4;
pub const SHIFT: u8 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeySpec {
    pub key: String,
    pub code: String,
    /// Windows 虛擬鍵碼。
    pub vk: u32,
    /// 按下後會打出的文字；沒有就是空字串。
    pub text: String,
    pub modifiers: u8,
}

const NAMED: &[(&str, &str, u32, &str)] = &[
    ("Enter", "Enter", 13, "\r"),
    ("Tab", "Tab", 9, ""),
    ("Escape", "Escape", 27, ""),
    ("Backspace", "Backspace", 8, ""),
    ("Delete", "Delete", 46, ""),
    ("Space", "Space", 32, " "),
    ("ArrowLeft", "ArrowLeft", 37, ""),
    ("ArrowUp", "ArrowUp", 38, ""),
    ("ArrowRight", "ArrowRight", 39, ""),
    ("ArrowDown", "ArrowDown", 40, ""),
    ("PageUp", "PageUp", 33, ""),
    ("PageDown", "PageDown", 34, ""),
    ("Home", "Home", 36, ""),
    ("End", "End", 35, ""),
];

pub fn parse(input: &str) -> Result<KeySpec, String> {
    let bad = || format!("看不懂的按鍵：{input}。可用例如 Enter、Tab、Escape、ArrowDown、Control+a 或單一字元。");
    // 單獨的「+」是字元，不是分隔符號。
    let (mods, name) = match input.strip_suffix("++") {
        Some(m) => (m, "+"),
        None if input == "+" => ("", "+"),
        None => input.rsplit_once('+').unwrap_or(("", input)),
    };
    let mut modifiers = 0;
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        modifiers |= match m.to_ascii_lowercase().as_str() {
            "control" | "ctrl" => CTRL,
            "shift" => SHIFT,
            "alt" => ALT,
            "meta" | "cmd" => META,
            _ => return Err(bad()),
        };
    }
    let printable = modifiers & (CTRL | ALT | META) == 0;
    if let Some((key, code, vk, text)) = NAMED.iter().find(|k| k.0.eq_ignore_ascii_case(name)) {
        let key = if *key == "Space" { " " } else { key };
        let text = if printable { text } else { "" };
        return Ok(KeySpec { key: key.into(), code: (*code).into(), vk: *vk, text: text.into(), modifiers });
    }
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return Err(bad()) };
    let c = if modifiers & SHIFT != 0 { c.to_ascii_uppercase() } else { c };
    let (code, vk) = if c.is_ascii_alphabetic() {
        (format!("Key{}", c.to_ascii_uppercase()), c.to_ascii_uppercase() as u32)
    } else if c.is_ascii_digit() {
        (format!("Digit{c}"), c as u32)
    } else {
        (String::new(), 0)
    };
    let text = if printable { c.to_string() } else { String::new() };
    Ok(KeySpec { key: c.to_string(), code, vk, text, modifiers })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_characters_and_modifiers() {
        assert_eq!(parse("enter").unwrap().vk, 13);
        let a = parse("Control+a").unwrap();
        assert_eq!((a.key.as_str(), a.modifiers, a.text.as_str()), ("a", CTRL, ""));
        assert_eq!(parse("Shift+a").unwrap().text, "A");
        assert_eq!(parse("Shift+Tab").unwrap().modifiers, SHIFT);
        assert_eq!(parse("+").unwrap().key, "+");
        assert_eq!(parse("Control++").unwrap().modifiers, CTRL);
        assert_eq!(parse("中").unwrap().text, "中");
        for bad in ["", "Enterr", "Hyper+a", "ab"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
