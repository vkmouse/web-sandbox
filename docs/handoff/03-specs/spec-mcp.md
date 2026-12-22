# 規格：MCP 功能

- 狀態：草稿（T3 到 T10 已實作，Linux 驗證；**Windows 路徑全部未實測**：`infra/native/windows.rs` 沒有編譯過，匯出前確認對話框（`native_confirm`）與批次檔只做了靜態與 `rfd` 原始碼核對；標「待驗證」或「未驗證」的項目未實測）
- 版本：v1
- 更新日期：2026-12-22
- 負責人：

需求見 `02-requirements/requirements-mcp.md`，進度見 `06-review/progress-mcp.md`。

## 現況（2026-12-21 讀碼結果）

- 一個 tao 視窗，三層 webview：shell、pages（每個 bookmark 一個）、overlay。
- `service/workspace.rs`：畫面狀態與規則，不碰 WebView，回傳 `Effects`。
- `api/host.rs`：持有所有 WebView，在主執行緒執行 `Effects`。
- `api/ipc.rs`：前端指令與 `UserEvent`。頁面 webview 沒有 ipc handler。
- 頁面第一次被點才建立；同 profile 共用 `WebContext`；改 bookmark 的 profile 會重建頁面。
- 匯出、匯入進行中（`Host.job`）會忽略其他指令；例外是取消：`cancel_transfer`，以及關閉面板（`close_overlay`，視同取消，`api/host.rs`）。
- 開新視窗：一般模式沒有處理（維持原行為）；`--mcp` 模式在原頁面開（T8）。
- 單一實例：啟動時鎖住 `WEB_SANDBOX_WEBVIEWS_DIR\.lock`（`infra/instance.rs`），一般模式與 `--mcp` 都適用。
- wry 0.55、tao 0.35、webview2-com 0.38，與參考專案相同。
- `web-sandbox/README.md` 的舊 `now`／`db_now` 範例已在 2026-12-21（T7 到 T10）移除，改寫並加了 MCP 一節（見 `CHANGELOG.md`）；2026-12-22 又加了建置、`WebView2Loader.dll`、備份與搬移的說明與路徑提醒，以及對話框的限制。README 與程式的一致性只核對了這些新增的部分，沒有逐段全部核對。

## 連線方式（已確認 2026-12-21）

`web-sandbox-app --mcp [--vision]`，只走 stdio。由 MCP client 啟動程式，視窗照常可用；stdin 關閉時程式結束。環境變數 `WEB_SANDBOX_DB_PATH` 與 `WEB_SANDBOX_WEBVIEWS_DIR` 須寫在 client 設定裡。

不採用：接到已開啟的程式（需本機 HTTP 或 named pipe，另外要做認證）。

## 執行緒與資料流

```
stdin → MCP 執行緒（標準函式庫執行緒，每個 request 一個）→ UserEvent::Mcp{請求, 回覆通道} → 主執行緒 Host
     → Workspace（回傳 Effects）→ WebView / CDP → 回覆通道 → stdout
```

WebView 只能在主執行緒操作。主執行緒不可阻塞等待頁面，腳本與 CDP 一律用 callback。

## 模組（建議位置）

| 位置 | 內容 | 參考來源 |
|---|---|---|
| `src/api/mcp/stdio.rs`、`tools.rs`、`mod.rs`（已完成，T3） | 協定、工具清單與 schema、`McpCall`／`ToolOutcome`、命令列參數；主執行緒入口在 `src/api/host_mcp.rs` | `src/stdio.rs`、`src/browser/tools.rs` |
| `src/service/automation/` | 等待載入、逾時、工作佇列、結果文字 | `src/browser/engine/` |
| `src/infra/page_runtime/` | 注入頁面的 `runtime.js` 與回傳通道 | `src/browser/page_runtime/` |
| `src/infra/native/` | 按鍵、座標點擊、截圖：Windows 走 WebView2 CDP（`windows.rs`），Linux 用 WebKitGTK 截圖加腳本事件（`linux.rs`） | `src/browser/platform/` |

參考專案的 page_runtime 有自己的回傳通道。頁面 webview 目前沒有 ipc handler，若要加：**只能接受工具結果，不可接受 `Cmd` 指令**，並確認網頁腳本無法偽造結果。

## 目標頁面

- `Workspace` 新增 `mcp_target: Option<u32>`（bookmark id），與 `focus` 分開。
- 不能直接呼叫 `open_bookmark`，它會放進使用者選取的窗格並搶焦點。需新增方法：
  - 沒有 `pane`：只建立頁面（留在背景），不改版面。
  - 有 `pane`：放進指定窗格，`focus` 不變，`focus_page` 為 false。
- 目標被關閉、刪除：清掉 `mcp_target`。
- `pane` 超過目前版面的格數：回錯誤，不自動切換版面。
- 頁面已在別的窗格又指定 `pane`：搬過去，原窗格留空；目標格原有的頁面退到背景。
- 設定面板開著時，管理工具照常執行；只有匯出、匯入進行中回「忙碌中」。
- 頁面重建或重新導向後，舊的 `ref` 失效。

## 頁面操作（T5、T6 實作）

- 不在頁面 webview 加 ipc handler。`infra/page_runtime/runtime.js` 每次用 `evaluate_script_with_callback` 執行，結果只走回傳值，頁面無法送 `Cmd`。腳本與網頁在同一個 JavaScript 環境，惡意網頁可以竄改自己頁面的讀取結果，所以結果一律當不可信資料。
- 導覽完成：收到回應（wry 的 `Started`）之後的 `Finished`。3 秒內沒有導覽請求時，網址有變（同頁導覽）算成功，否則回錯誤。單一工具上限 30 秒。
- 點擊、輸入、捲動：做完等 0.5 秒看有沒有導覽，有就等它載完。
- `wait_for`：每 0.5 秒檢查一次。

## 需要先驗證的事（待驗證）

| 編號 | 問題 | 影響 |
|---|---|---|
| V1 | `windows_subsystem = "windows"` 的執行檔由 MCP client 啟動時，stdio 是否正常 | 連線方式 |
| V2 | 隱藏的頁面能否執行腳本、CDP 輸入、截圖（Windows、Linux） | 若不行，`screenshot`、`click_at` 先把頁面放進窗格 |
| V3 | overlay 開啟時，CDP 輸入與截圖的行為 | 是否要回「忙碌中」 |

### 驗證進度（2026-12-21，T2，Claude）

使用者決定：所有需要 Windows 的驗證都由使用者之後自己做，**不擋任何任務**。以下是目前已知的狀態與風險。

| 編號 | 結果 | 依據 |
|---|---|---|
| V1 | 未驗證，需要 Windows；**不擋 T3**（2026-12-21 使用者決定），由使用者之後自己驗 | `main.rs` 有 `windows_subsystem = "windows"`；Linux 沒有這個問題，驗不出來。若失敗，連線方式要回頭改 |
| V2 腳本 | 讀碼有先例，**未實測於 MCP 情境** | `api/host_transfer.rs`：匯出、匯入用 `with_visible(false)` 的頁面 webview，以 `evaluate_script_with_callback` 執行腳本並取回結果（CHANGELOG 只記載 Linux 上修過匯出、匯入，Windows 是否驗證過沒有記錄） |
| V2 CDP 輸入、截圖 | 未驗證，需要 Windows，**不擋 T7**；T7 先照第 13 題把背景頁面放進窗格再操作 | WebKitGTK 沒有 CDP，wry 也沒有截圖 API，Linux 已改用 WebKitGTK 截圖與腳本事件（`src/infra/native/linux.rs`，Linux 實測通過；按鍵與點擊的 `isTrusted` 為 false）。Windows 的 `windows.rs` 沒編譯過 |
| V3 | 未驗證，需要 Windows，**不擋任何任務**；沒驗證前 overlay 開啟時一律回「忙碌中」較安全 |
| 對話框（原生輸入，Windows） | **未驗證**，需要 Windows。2026-12-22 改成跨平台的腳本做法（見「其他行為」），Linux 的 Rust 單元測試涵蓋狀態機，沒有在 Windows 或真實 CDP 輸入下跑過 | `windows.rs` 沒動也沒編譯過；`runtime.js` 的靜音視窗與 `waits.rs` 的 `Stage::Dialogs` 與平台無關，但「CDP 送出的按鍵或點擊觸發的對話框，是否都落在 3 秒視窗內被攔下」只能在 Windows 驗 |
| 匯出前確認、檔案對話框（Windows） | **未驗證**，只做了靜態與原始碼核對 | `host_transfer.rs` 的 `native_confirm` 在非 Linux 用 `rfd::MessageDialog`（`YesNo`），沒有指定預設按鈕；`rfd` 0.15.4 的 `win_cid/message_dialog.rs` 也沒有設預設按鈕旗標（沒有 `MB_DEFBUTTON*`）。依 Win32 慣例預設可能是第一顆「是」，與 Linux 版預設「取消」不同；同一個檔案另有 TaskDialog 路徑（`TDCBF_YES_BUTTON | TDCBF_NO_BUTTON`），實際用哪一條（取決於 `rfd` 的 feature）沒有確認。這些都只讀了原始碼，沒實測，也還沒處理 |
| `build.bat`、`pack.bat`、`unpack.bat`、`run.bat` | **未驗證**，這輪沒有執行過（開發容器不是 Windows；使用者先前在 Windows 上用過哪些部分，沒有記錄） | 只讀了內容與 diff：`build.bat` 固定 Docker 映像的 Rust 版本並把 `WebView2Loader.dll` 複製到輸出資料夾，`pack.bat`／`unpack.bat` 改成可帶 zip 路徑參數；`run.bat` 的 PowerShell 篩選同樣沒在 Windows 跑過 |

## 其他行為

- 匯出、匯入進行中：工具回「忙碌中」，不能默默丟掉請求。
- 開新分頁（已確認 2026-12-21，T8 已實作）：`--mcp` 模式用 `with_new_window_req_handler` 在原頁面開啟（`target=_blank`、`window.open` 皆測過）。依賴 `window.opener` 的彈出登入可能失效。
- JavaScript 對話框（T8 實作，2026-12-22 補強）：AI 操作期間，`confirm` 一律當作取消、`prompt` 當作沒輸入、`alert` 直接略過，訊息附在工具結果；使用者自己操作時不受影響。沒有用參考專案的做法，見 `DECISIONS.md`。分兩條路：
  - 腳本動作（`click`、`type_text`、`press_key`，以及 Linux 上的 `click_at`）：`runtime.js` 的 `quietly()` 在動作期間暫時換掉三個函式。`type_text` 整段（包括觸發 `input`／`change` 處理程式）都包在裡面。
  - 原生輸入（按鍵、座標點擊；Windows 走 CDP）：動作在送出「之後」才在頁面發生，包不住。改成頁面裡裝一次永久包裝，只有前置腳本（`focus`、`check_click`）開的 3 秒「靜音視窗」內才攔截，視窗外一律交給原本的函式；動作做完，`waits.rs` 的 `Stage::Dialogs` 用 `end_quiet` 關窗並取回訊息，接在結果後面。視窗會自己過期，所以工具逾時或失敗也不會讓使用者之後的對話框被吞掉。
  - **攔不到的**：`beforeunload`（「離開此頁？」）、視窗外才非同步跳出的對話框，以及頁面在包裝之前就存下原函式的情況。這時工具等到 30 秒上限，回錯誤，訊息說明可能被對話框擋住、請使用者在視窗裡處理，再用 `browser_snapshot` 看狀態。
  - 驗證：`waits.rs` 的單元測試涵蓋收尾流程；`runtime.js` 這部分這輪沒有在真實 WebView 重跑端對端（`04-assets/mcp-e2e.py` 沒重跑）。Windows 未驗證，見上表。
- 匯出、匯入（設定面板）：匯入檔涵蓋的網站（origin）超過 200 個（`service/transfer.rs` 的 `MAX_ORIGINS`）就回錯誤、不匯入；每個網站最多等 15 秒（`PROBE_TIMEOUT`）。進行中可以取消：面板上的「取消」，或關閉面板（`cancel_transfer`）；匯出要到最後才寫檔，取消時磁碟上不會留下檔案；匯出時 profile 涉及的網站超過 200 個也會直接拒絕（在跳出任何對話框之前）。匯出檔不加密，所以匯出前先跳明文警告確認（`confirm_plaintext_export`），同意後才開選檔對話框、才寫檔；Linux 的確認框預設按鈕是「取消」，Windows 見上表。寫檔用每次重新建立的暫存檔（`create_new`，不沿用舊檔的權限、不跟著符號連結；Unix 權限 0600；`sync_all` 後才改名；失敗就刪掉暫存檔）。Windows 沒有另外限制檔案權限，誰讀得到由所在資料夾決定。
- 設定面板的輸入（`OverlayView.vue`）：輸入法組字中（`isComposing` 或 `keyCode` 229）的 Enter 與 Esc 不當成面板指令；有未儲存的修改時，切換項目、分頁或關面板前先問「放棄未儲存的修改？」；新增草稿與匯出入進行中都有「取消」。`OverlayView.test.ts` 有對應的單元測試；**沒有**在真實輸入法（WebView2、WebKitGTK）下實測組字。
- 除錯通道：`WEB_SANDBOX_DEBUG`、測試頁面伺服器與 `/__cmd` 通道、`WEB_SANDBOX_TRANSFER_FILE`（略過檔案對話框）只存在於 debug 建置（`cfg(debug_assertions)`）。release 建置的 `infra::debug::enabled()` 固定是 `false`、不讀環境變數，`infra/fixture.rs` 也不會編進執行檔，所以正式版即使環境裡有這個變數也不會開本機連接埠。依據是原始碼（`debug.rs`、`main.rs`、`infra/mod.rs`）與 commit 前實跑的 `cargo check --release --locked`（無警告）；沒有實際啟動 release 版驗證。
- 單一實例（T9 已實作）：同一份資料夾不可同時開兩個程式。`run.bat` 改為只關閉命令列不含 `--mcp` 的實例。
- 截圖與座標點擊遇到背景頁面（T7）：先放進窗格，優先空格，其次使用者沒選取的最後一格，只有一格就用那一格；做完不還原。設定面板（overlay）開著時，按鍵、截圖、座標點擊回「忙碌中」。
- log 只寫 stderr。
