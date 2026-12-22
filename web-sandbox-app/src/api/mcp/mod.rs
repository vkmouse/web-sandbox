//! MCP（Model Context Protocol）：讓 AI 透過 stdio 操作 web-sandbox 的頁面。
//!
//! 由 MCP client 以 `web-sandbox-app --mcp [--vision]` 啟動；視窗照常顯示。
//! **stdout 只能寫協定訊息**，所有 log 都走 stderr。stdin 關閉時程式結束。
//! 設計見 `docs/handoff/03-specs/spec-mcp.md`。
pub mod manage;
pub mod stdio;
pub mod tools;

use serde_json::Value;
use std::sync::mpsc::Sender;

/// 啟動選項。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpOptions {
    /// `--vision`：開放 `browser_screenshot`、`browser_click_at`。
    pub vision: bool,
}

/// 從命令列參數取出 MCP 選項。沒有 `--mcp` 就回 `None`，程式行為與以前完全相同
/// （其他不認得的參數一律忽略，沿用原本的行為）。
pub fn parse_args<S: AsRef<str>>(args: &[S]) -> Result<Option<McpOptions>, String> {
    let has = |flag: &str| args.iter().any(|a| a.as_ref() == flag);
    match (has("--mcp"), has("--vision")) {
        (true, vision) => Ok(Some(McpOptions { vision })),
        (false, true) => Err("--vision 必須和 --mcp 一起使用".to_string()),
        (false, false) => Ok(None),
    }
}

/// client 送來的一次工具呼叫，從 MCP 執行緒交給主執行緒的 Host 處理。
/// WebView 只能在主執行緒操作，所以結果要透過 `reply` 送回來；主執行緒不可為了等頁面而阻塞。
#[derive(Debug)]
pub struct McpCall {
    /// 完整工具名稱，例如 `browser_snapshot`。
    pub tool: String,
    /// 已確認是 JSON 物件（沒帶參數時是空物件）。
    pub args: Value,
    pub reply: Sender<ToolOutcome>,
}

/// 工具執行結果。`Error` 會以 `isError: true` 回給 client（工具本身失敗，不是協定錯誤）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolOutcome {
    Text(String),
    /// PNG（base64）加一段說明。
    Image { data: String, text: String },
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_mcp_flag_means_normal_start() {
        assert_eq!(parse_args::<&str>(&[]), Ok(None));
        assert_eq!(parse_args(&["--something-else"]), Ok(None));
    }

    #[test]
    fn mcp_flag_enables_mcp_without_vision() {
        assert_eq!(parse_args(&["--mcp"]), Ok(Some(McpOptions { vision: false })));
    }

    #[test]
    fn vision_flag_needs_mcp() {
        assert_eq!(parse_args(&["--mcp", "--vision"]), Ok(Some(McpOptions { vision: true })));
        assert_eq!(parse_args(&["--vision", "--mcp"]), Ok(Some(McpOptions { vision: true })));
        assert!(parse_args(&["--vision"]).is_err());
    }
}
