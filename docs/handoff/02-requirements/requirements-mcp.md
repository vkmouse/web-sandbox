# 需求：MCP 功能

- 狀態：草稿
- 版本：v1
- 更新日期：2026-12-21
- 負責人：

## 目標

讓 AI 透過 MCP 操作 web-sandbox 的頁面，沿用各 profile 的登入狀態。參考 https://github.com/vkmouse/webview-browser-mcp 。

## 名詞

| 名詞 | 意思 |
|---|---|
| profile | 一組 cookie 與登入狀態，本身沒有頁面 |
| bookmark | 名稱、網址、所屬 profile；每個最多一個頁面 |
| 窗格 | 畫面上的 1、2、4 格；MCP 編號從 1 開始 |
| 目標頁面 | AI 目前操作的 bookmark 頁面，與使用者選取的窗格分開記 |

使用者說的「選擇視窗」在此解讀為選擇窗格或背景頁面（程式只有一個系統視窗）。已確認（2026-12-21，見 `DECISIONS.md`）。

## 工具

### 新增（管理）

| 工具 | 參數 | 回傳或效果 |
|---|---|---|
| `browser_list_profiles` | 無 | id、名稱、bookmark 數 |
| `browser_list_pages` | `profile_id?` | bookmark_id、名稱、profile_id、狀態（未開啟、背景、第 N 格）、目前網址、是否為目標 |
| `browser_select_page` | `bookmark_id`、`pane?` | 設為目標頁面；未開啟就建立；有 `pane` 就放進該格 |
| `browser_set_layout` | `count`（1、2、4） | 切換版面 |

選 profile 的做法：用 `browser_list_pages` 的 `profile_id` 篩選，再 `browser_select_page`。已確認不提供獨立的 `browser_select_profile`（2026-12-21）。

### 沿用（使用者指定）

`browser_navigate`、`browser_snapshot`、`browser_find`、`browser_click`、`browser_type_text`、`browser_get_text`、`browser_wait_for`、`browser_go_back`、`browser_reload`、`browser_scroll`、`browser_press_key`、`browser_screenshot`、`browser_click_at`

參數以參考專案 commit `c8d1c72` 的 `src/browser/tools.rs` 為準。全部作用在目標頁面。`screenshot` 與 `click_at` 需加 `--vision`（沿用參考專案）。

## 不在第一版

- 刪除 profile 或 bookmark（目前需使用者在畫面上確認）
- 匯出、匯入（檔案含登入資料且未加密）
- 新增、改名
- 用某個 profile 開臨時網址（`browser_open_page`）
- 上傳、下載、新增 bookmark（2026-12-21 使用者確認第一版不需要）

## 驗收條件

1. MCP client 能完成：列出 profile → 列出頁面 → 選頁面 → snapshot → 點擊與輸入。
2. 兩個不同 profile 的頁面，各自保有登入狀態。
3. AI 操作期間，使用者點別的窗格，目標頁面不變。
4. 沒選目標、或目標已被關閉、刪除時，回傳清楚的錯誤，不會當掉。
5. `browser_navigate` 只接受 http 與 https，且不改 bookmark 存的網址。
6. MCP 模式下 stdout 只有協定內容。
7. 不加 `--mcp` 時行為與現在相同，既有測試全部通過。
8. Windows 實機通過 1 到 5。由使用者自己驗證，不擋任何開發任務（2026-12-21 決定）。

## 安全

- AI 可操作已登入的帳號。不提供讀取 cookie 或 localStorage 的工具。
- 頁面內容是不可信資料，可能含有誘導 AI 的文字；工具說明需提醒。
