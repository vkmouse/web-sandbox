# 變更記錄

## 2026-12-23（4 格回 1 格、全螢幕底部黑帶）
- [修改] Ctrl+方向鍵轉換表：4 格上列 Ctrl+上、下列 Ctrl+下回到 1 格，選取格內容成為唯一窗格，其他 bookmark 退到背景（頁面保留）；2 格上下分 4、1 格上下不動維持
- [修改] Windows 最大化／全螢幕底部黑帶：on_resize 不再以尺寸是否改變決定重排、全螢幕旗標以視窗實際狀態為準、進入全螢幕先用當下尺寸重排、ScaleFactorChanged 也重排
- Windows 實機未驗證（黑帶根因依截圖高度與事件順序推斷）

## 2026-12-23（別名最多 3 字、側邊欄文字不跳動）
- [修改] 別名上限 8 字改 3 字（前後端驗證）；既有超過 3 字不截斷資料，編輯儲存時才要求改短
- [修改] 摺疊寬 48→64px，摺疊與展開同一列高、字級、左距，狀態標記固定左欄，把手覆蓋同一位置
- Windows 與實機未驗證

## 2026-12-23（移動窗格改用 Ctrl+方向鍵）
- [修改] 移動窗格與分割版面的觸發鍵由 Win+方向鍵改成 Ctrl+方向鍵（Win 組合鍵會被系統或遠端環境吃掉），轉換表不變
- [刪除] web-sandbox-app/src/infra/native/win_snap.rs：Win 低階鍵盤 hook
- [新增] web-sandbox-app/src/service/shortcut.rs：Linux、Windows 共用的按鍵判定與測試
- [修改] web-sandbox-app/src/api/host.rs、main.rs：攔截 Ctrl+方向鍵；網頁與輸入框不再收到這組按鍵（原本的逐字跳移失效）
- Windows 與實機操作未驗證

## 2026-12-23（側邊欄重新設計）
- [新增] web-sandbox-ui/src/views/BookmarkRow.vue：扁平列、固定列高、狀態固定位置、SVG 把手
- [修改] web-sandbox-ui/src/views/ShellView.vue 與測試、style.css：改用列元件與 token；展開不再列 profile；1 格時不標編號
- [修改] 02-requirements/requirements.md、DECISIONS.md：同步說明
- Windows 與實機拖曳未驗證

## 2026-12-23（bookmark 排序）
- [修改] web-sandbox-app/src/service/store.rs：`bookmarks.sort_order` 欄位（舊資料庫只補欄、預設 0）、查詢 `ORDER BY sort_order, id`、新增排最後、整批重排（單一交易）
- [修改] web-sandbox-app/src/api/ipc.rs、api/host.rs、service/workspace.rs：指令 `reorder_bookmarks`
- [新增] web-sandbox-ui/src/composables/useReorder.ts、core/reorder.ts、views/__tests__/ShellView.reorder.test.ts
- [修改] web-sandbox-ui/src/views/ShellView.vue：展開時拖曳把手與 Alt+↑/↓
- 匯出檔格式不變：依顯示順序寫出，匯入依檔案順序接在最後
- Windows 與實機拖曳未驗證

## 2026-12-23（網址列可輸入網址）
- [新增] web-sandbox-ui/src/core/address.ts：網址檢查與補協定
- [修改] web-sandbox-ui/src/views/ShellView.vue 與測試：點網址列編輯，Enter 前往、Esc／失焦還原
- [修改] web-sandbox-app/src/api/ipc.rs、api/host.rs、service/workspace.rs：指令 `focus_address`、`navigate_pane`
- [修改] 02-requirements/requirements.md、DECISIONS.md：同步說明
- Windows 與實機操作未驗證

## 2026-12-23（側邊欄顯示別名）
- [修改] web-sandbox-ui/src/views/ShellView.vue 與測試：摺疊與展開都顯示別名，空別名顯示完整名稱
- [刪除] web-sandbox-ui/src/core/shortLabel.ts 與測試
- [修改] 02-requirements/requirements.md、DECISIONS.md：同步說明
- Windows 與實機視覺未驗證

## 2026-12-22（摺疊側邊欄顯示短標籤）
- [新增] web-sandbox-ui/src/core/shortLabel.ts 與測試：由 bookmark／profile 名稱推導短標籤
- [修改] web-sandbox-ui/src/views/ShellView.vue 與測試：摺疊時圖示改顯示短標籤，圖示改為 36×32 圓角方形，寬度不變
- [修改] 02-requirements/requirements.md、DECISIONS.md：同步說明
- Windows 與實機視覺未驗證

## 2026-12-22（選取窗格改用淡邊框）
- [修改] web-sandbox-ui/src/views/ShellView.vue、style.css：移除上緣藍條，選取窗格改 1px 淡邊框，未選取窗格的文字調暗
- [修改] web-sandbox-app/src/service/layout.rs：頁面左、右、下內縮 1px 讓邊框露出
- [修改] 02-requirements/requirements.md、DECISIONS.md：同步說明
- Windows 與實機視覺未驗證

## 2026-12-22（review 後修正、文件如實化、單一 commit 重新推）
- [新增] web-sandbox-app/Cargo.lock、web-sandbox-ui/package-lock.json：鎖定檔納入版控（.gitignore 放行）
- [修改] build.bat：Docker 映像的 Rust 版本固定為 1.100.1（`RUST_VERSION`），建置後把 WebView2Loader.dll 複製到輸出資料夾；訊息與註解全用英文（含 goto 標籤）。Windows 上沒執行過
- [修改] pack.bat、unpack.bat：zip 路徑可當參數（預設 `%USERPROFILE%\Downloads\web-sandbox.zip`），顯示路徑時加引號，路徑含 `&`、`)` 或空白也不會語法錯誤。Windows 上沒執行過
- [修改] web-sandbox-app/src/infra/debug.rs、fixture.rs、mod.rs、main.rs、api/ipc.rs、api/host.rs：除錯通道（`WEB_SANDBOX_DEBUG`、`/__cmd`、`WEB_SANDBOX_TRANSFER_FILE`）只編進 debug 建置，release 忽略環境變數；連接埠被佔用時不再 panic
- [修改] web-sandbox-app/src/service/transfer.rs、api/host_transfer.rs、api/ipc.rs、api/host.rs：匯入檔與匯出涉及的網站數上限 200；匯出入進行中可取消（`cancel_transfer`，關閉面板視同取消），匯入取消會移除剛建立的 profile；匯出前先用原生確認框說明未加密，同意後才選檔與寫檔；暫存檔用 `create_new`、Unix 0600、`sync_all`，失敗刪除
- [修改] web-sandbox-app/src/infra/page_runtime/runtime.js、service/automation/waits.rs：原生輸入（按鍵、座標點擊）的對話框改用 3 秒靜音視窗，`Stage::Dialogs` 取回訊息；`type_text` 整段包進 `quietly`；逾時訊息說明可能被對話框擋住。`beforeunload` 攔不到，Windows 路徑未驗證
- [修改] web-sandbox-app/src/api/mcp/tools.rs、service/automation/address.rs：`browser_press_key`、`browser_click_at` 的說明註明 Linux 是腳本模擬；網址協定檢查改用 `has_explicit_scheme`
- [修改] web-sandbox-app/src/service/workspace.rs：`focus()` 只在 debug 與測試編譯（消除 release 警告）
- [修改] web-sandbox-ui/src/views/OverlayView.vue、__tests__/OverlayView.test.ts：輸入法組字中的 Enter／Esc 不當成面板指令；未儲存的修改先確認；匯出入進行中的「取消」；欄位說明文字調整
- [修改] README.md：建置（Rust 版本、`WebView2Loader.dll`）、備份與搬移與路徑提醒、對話框的限制
- [修改] 06-review/progress-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：Windows 未實測、`beforeunload` 攔不到、未驗證與已知限制如實記錄
- [修改] 整個 repo 改成單一 commit 重新推到新的 vkmouse/web-sandbox；舊 commit hash（`fff70cd` 等）只對舊歷史有效，新 repo 查不到

## 2026-12-21（改寫 commit 作者並建立 remote）
- [修改] 全部 25 個 commit 的作者與提交者改為 `vkmouse <33388935+vkmouse@users.noreply.github.com>`，所有 commit hash 因此改變；檔案內容不變
- [修改] 06-review/progress-mcp.md、CHANGELOG.md：舊 commit hash 換成新的
- [新增] git remote `origin`：https://github.com/vkmouse/web-sandbox.git，T0 達成

## 2026-12-21（MCP T7 到 T10 按鍵、截圖、新分頁、對話框、單一實例）
- [新增] web-sandbox-app/src/infra/native/、service/automation/keys.rs：`browser_press_key`、`browser_screenshot`、`browser_click_at`（Windows 走 CDP 未編譯；Linux 截圖加腳本事件）
- [新增] web-sandbox-app/src/infra/instance.rs：同一份資料夾只能開一個程式
- [修改] web-sandbox-app/src/api/、service/workspace.rs、infra/page_runtime/runtime.js、Cargo.toml：`--mcp` 時新分頁在原頁面開、對話框不卡住、背景頁面截圖自動放進窗格
- [修改] run.bat：只關閉不是 MCP 啟動的實例
- [修改] README.md：移除過時的 `now`／`db_now` 說明，新增 MCP 一節
- [新增] docs/handoff/04-assets/mcp-e2e.py、mcp-e2e-mouse.py：Linux 端對端測試（18 項；另 8 項用真實滑鼠事件驗收條件 3）
- [修改] 06-review/progress-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：狀態、交接筆記、實作決定

## 2026-12-21（MCP T5、T6 頁面操作與導覽）
- [新增] web-sandbox-app/src/service/automation/：網址檢查與等待狀態機
- [新增] web-sandbox-app/src/infra/page_runtime/：注入頁面的讀取與操作腳本
- [修改] web-sandbox-app/src/api/（mcp/manage.rs、host.rs、host_mcp.rs、ipc.rs）：10 個頁面工具可用
- [修改] 06-review/progress-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：狀態、交接筆記、實作決定

## 2026-12-21（MCP T4 管理工具）
- [新增] web-sandbox-app/src/api/mcp/manage.rs：管理工具的參數檢查與分派；匯出匯入中回「忙碌中」
- [修改] web-sandbox-app/src/service/workspace.rs：新增 AI 目標頁面，與使用者選取的窗格分開；目標關閉或刪除時清除
- [修改] web-sandbox-app/src/api/host_mcp.rs、api/mcp/mod.rs：`browser_list_profiles`、`browser_list_pages`、`browser_select_page`、`browser_set_layout` 可用；其他工具沒有目標頁面時回錯誤
- [修改] 06-review/progress-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：T4 狀態、交接筆記、行為決定、更正過時敘述

## 2026-12-21（MCP T3 骨架）
- [新增] web-sandbox-app/src/api/mcp/（mod.rs、stdio.rs、tools.rs）：`--mcp [--vision]` 走 stdio，列出 17 個 browser_* 工具（4 個管理、13 個沿用，`--vision` 才有 screenshot 與 click_at）；25 項單元測試
- [新增] web-sandbox-app/src/api/host_mcp.rs：主執行緒收到工具呼叫，目前一律回「尚未實作」
- [修改] web-sandbox-app/src/api/ipc.rs、api/host.rs、api/mod.rs、main.rs：`UserEvent::Mcp`、`UserEvent::McpClosed`；stdin 關閉時程式結束；不加 `--mcp` 時行為不變
- [修改] 06-review/progress-mcp.md：T3 完成（eab8b21），交接筆記與下一步（T4）
- [修改] 03-specs/spec-mcp.md、DECISIONS.md：不用 tokio，改標準函式庫執行緒；記錄 T3 的實作決定

## 2026-12-21（MCP 探索與文件，未改程式）
- [新增] 02-requirements/requirements-mcp.md：MCP 工具清單、範圍、驗收條件
- [新增] 03-specs/spec-mcp.md：現況、設計建議、待驗證項目
- [新增] 06-review/progress-mcp.md：任務表、接手方式、測試基準
- [修改] 06-review/progress-mcp.md：認領 T2（讀碼可得的部分），寫入交接筆記，卡在 T1 決定、T0 commit 授權與 Windows 環境
- [修改] 03-specs/spec-mcp.md：新增「驗證進度」，記錄 V1、V2、V3 目前只有讀碼結果，未實測；連線方式與開新分頁標為已確認
- [修改] DECISIONS.md：新增「確認 MCP 第 12 到 17 題」
- [修改] 06-review/open-questions.md（v4 → v5）：第 12 到 17 題移到已解決
- [修改] 02-requirements/requirements-mcp.md：「選擇視窗」解讀、不提供選 profile 工具、第一版不含上傳下載與新增 bookmark 標為已確認
- [修改] 06-review/progress-mcp.md：T1 完成，交接筆記更新
- [修改] 06-review/progress-mcp.md：T0 已 commit（3935246、6035ce2）但尚未設定 remote，T2 的 Windows 驗證改由使用者自己做
- [修改] 06-review/progress-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：T3 前置改為只有 T1，V1 不再擋 T3，風險與交接筆記已寫明
- [修改] 06-review/progress-mcp.md、02-requirements/requirements-mcp.md、03-specs/spec-mcp.md、DECISIONS.md：所有任務都不再等 Windows（T2 改完成、T7 前置只留 T4、T10 完成標準不含 Windows 實機、驗收條件 8 由使用者自己驗）
- [修改] 06-review/open-questions.md（v3 → v4）：新增第 12 到 17 題
- [修改] DECISIONS.md：新增 1 筆 MCP 決策
- [修改] README.md：開頭指向 MCP 進度表

## 2026-12-21
- [修改] 啟動失敗與 panic 會寫進執行檔旁的 `web-sandbox-error.log`（main.rs）；run.bat 啟動後確認程式還在，閃退時顯示記錄，找不到執行檔或記錄是空的時提示先執行 build.bat
- [修改] 資料改存 SQLite（`profiles`、`bookmarks` 兩張表），不再用 state.json：資料庫檔路徑改由環境變數 `WEB_SANDBOX_DB_PATH` 指定，各 profile 瀏覽資料夾改由 `WEB_SANDBOX_WEBVIEWS_DIR` 指定，取代 `WEB_SANDBOX_DATA_DIR`；兩個都必填、沒有 fallback（main.rs、api/host.rs、service/store.rs、domain/models.rs、run.bat、README.md、Cargo.toml 新增 rusqlite）。舊的 state.json 不做移轉
- [修改] service/store.rs：新增、修改、刪除先寫資料庫、成功才更新記憶體；`import_profile` 改回傳 Result，匯入失敗時 profile 與 bookmark 都不會留下（api/host_transfer.rs 同步處理）
- [修改] Profile 新增 `data_dir`（UUID）欄位，瀏覽資料夾改為「資料根目錄/<data_dir>」，不再用 `profile-<id>`，與 id、名稱脫鉤（domain/models.rs、service/store.rs、service/cleanup.rs、api/host.rs）。舊的 state.json 不做移轉
- [修改] 修正 Linux 上「匯入／匯出」按了沒反應且視窗卡死：檔案對話框改用 gtk 的 FileChooserDialog（api/host_transfer.rs），Cargo.toml 的 rfd 只在非 Linux 使用
- [修改] 刪除 profile 時一併刪除它的瀏覽資料夾
- [新增] 右鍵點左側 bookmark 關閉它的頁面
- [修改] web-sandbox-app/src/api/host.rs：修正 Windows 開啟網頁後設定面板被網頁蓋住
- [修改] web-sandbox-app/src/api/host.rs：Windows 點進頁面時選取該窗格（原本只有 Linux）
- [新增] web-sandbox-app/src/service/transfer.rs、api/host_transfer.rs：profile 匯出與匯入（`.wsprofile`）
- [修改] web-sandbox-ui/src/views/OverlayView.vue：Profiles 分類加上「匯出…」「匯入 Profile…」

## 2026-12-21
- [修改] 程式與 requirements.md、DECISIONS.md：點別格的 bookmark 改為搬到選取窗格；選取窗格網址列換色；左側 bar 區分運行中與未運行

## 2026-12-20（窗格改成顯示 bookmark）
- [修改] 02-requirements/requirements.md：資料模型改為「profile = 瀏覽資料、bookmark = 窗格內容」；新增「窗格與頁面」；新增、修改、刪除改成左側 `+` 的管理視窗（Bookmarks／Profiles 兩個分頁）；邊界情況改寫
- [修改] 03-specs/spec-architecture.md：指令來源表更新（移除右鍵選單與 Profiles，新增 `open_manage`）
- [修改] 06-review/open-questions.md（v2 → v3）：原第 1、3 題已解決，第 6 題改寫，新增第 10、11 題與待辦
- [修改] DECISIONS.md：新增 7 筆（其中「縮小版面退背景」是 Claude 的假設、管理視窗的取消行為是 Claude 補的細節，尚未確認）
- [修改] 程式（`web-sandbox-app`、`web-sandbox-ui`）：窗格存 bookmark；頁面以 bookmark 為單位、第一次點才建立、同 profile 共用 WebContext；管理視窗取代右鍵選單與 Profiles 按鈕；刪除 profile 不再自動縮小版面。Rust 97 項、前端 68 項測試通過
- 影響範圍：`07-prototype/` 是舊原型快照，**未更新**，仍是「窗格對應 profile」的做法；`04-assets/index.html` 仍是舊概念原型
- 尚未驗證：同 profile 的 bookmark 是否真的共用登入（Linux、Windows）

## 2026-12-18（F11 全螢幕與原型入庫）
- [新增] 07-prototype/：原型原始碼快照（Rust + Vue，不含 `target/`、`node_modules/`、`dist/`），含 `README.md`（建置、執行、快捷鍵、除錯變數）與保留的框架說明 `readme-framework.md`
- [修改] README.md：結構定義與資料夾用途表加入 `07-prototype/`
- [修改] 02-requirements/requirements.md：新增「快捷鍵」，F11 切換全螢幕
- [修改] 06-review/review-2026-12-18.md：新增 F11 驗證結果、按鍵重複事件的觀察、離開全螢幕前先縮小版面的說明，更新遺留除錯程式
- [修改] 06-review/open-questions.md：新增第 9 題（全螢幕時介面處理與 Esc），待辦加入縮小視窗與按鍵重複來源的確認
- [修改] DECISIONS.md：新增 2 筆（F11 行為、原型放進 handoff）
- [修改] 原型程式：`main.rs` 加入 F11 與防彈跳，`host.rs` 加入 `toggle_fullscreen()`（已同步到 07-prototype）

## 2026-12-18（原型驗證後）
- [新增] 06-review/review-2026-12-18.md：Rust + Vue 最小原型（Linux）的位置、執行方式、驗證結果、發現的問題、遺留除錯程式
- [修改] 03-specs/spec-architecture.md（v1 → v2）：加入原型驗證後的三層結構與指令來源限制，逐項更新風險狀態，新增 Linux `gtk::Fixed` 擺放陷阱，更新開發順序
- [修改] 06-review/open-questions.md（v1 → v2）：原第 8 題移到已解決，第 1、6 題補充原型觀察，新增 Windows 驗證問題與待辦清單
- [修改] DECISIONS.md：更新「前端網頁技術加 Rust」一筆的驗證狀態，新增 3 筆（透明 overlay、指令依來源限制、Linux 自行擺放 webview），皆尚未經使用者確認或屬技術細節
- [修改] 原型程式（`/workspaces/mcp-devbox/workspace/multi-profile-poc/`，不在本資料夾內）：新增 `Container::place()` 修正窗格位置與視窗被撐大的問題，加入除錯輸出
- 影響範圍：Windows 尚未驗證，右鍵選單、編輯、刪除確認、新增與刪除 profile、視窗縮放尚未驗證，Profiles 改名尚未實作

## 2026-12-18
- [新增] README.md：資料夾結構、命名與更新規則
- [新增] 04-assets/index.html：多 profile 瀏覽器概念原型（舊版，左側 bar 仍列 profile，尚未改成 bookmark）
- [新增] 02-requirements/requirements.md：版面、資料模型、bookmark 與 profile 增刪修、驗證與刪除確認
- [新增] 03-specs/spec-architecture.md：前端網頁介面加 Rust 邏輯的架構建議與風險
- [新增] 06-review/open-questions.md：8 項待確認問題
- [新增] DECISIONS.md：6 筆決策，其中 1 筆為建議、尚未確認
- [新增] CHANGELOG.md：本檔
