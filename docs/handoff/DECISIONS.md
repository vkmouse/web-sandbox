# 決策記錄

## 2026-12-23 側邊欄改為扁平列
- 決定：使用者要求側邊欄依克制的工具型介面標準重做，版式由 Claude 設計
- Claude 的設計（未經使用者確認）：展開只顯示別名，profile 與名稱移到停留提示（避免帳號重複）；1 格時不標窗格編號；把手只在停留、焦點、選取列時出現
- 取代：「展開時色塊下方列 profile」與色塊樣式

## 2026-12-22 review 後的修正、文件如實化、重開 repo
- 決定：review 發現的問題由使用者同意修改，Claude 與其他帳號分工實作。以下是會影響後續維護的取捨；逐項的未驗證範圍見 `03-specs/spec-mcp.md`「驗證進度」。
  - **原生輸入的對話框（原生按鍵、座標點擊）**：用跨平台的腳本做法。頁面裡裝一次永久的 `alert`／`confirm`／`prompt` 包裝，只有前置腳本（`focus`、`check_click`）開的 3 秒「靜音視窗」內才攔截，動作做完用 `end_quiet` 關窗並取回訊息（`runtime.js`、`waits.rs` 的 `Stage::Dialogs`）。腳本動作（`click`、`type_text`、`press_key`）維持原本的 `quietly()`，`type_text` 整段都包進去。
    - 原因：Windows 走 CDP 送出輸入，對話框在送出之後才跳出，包不住；而 `windows.rs` 在這個環境無法編譯、無法驗證，不想在看不到結果的程式上動刀。
    - 替代方案：(a) 只縮短 30 秒逾時——對話框還在，只是更早失敗，沒解決；(b) 改 `windows.rs` 用 WebView2／CDP 的對話框事件處理——可能更完整（連 `beforeunload` 都有機會），但需要 Windows 編譯與實測，沒有評估也沒有做；(c) 永久覆寫、不設視窗——會吞掉使用者自己操作時的對話框。
    - **限制（不要當成已解決）**：`beforeunload` 攔不到；視窗外才非同步跳出的對話框攔不到；頁面在包裝之前就存下原函式的也攔不到。這些情況工具等到 30 秒上限才回錯誤，錯誤訊息已說明可能被對話框擋住。Windows 路徑整體**未驗證**。
    - 影響範圍：`infra/page_runtime/runtime.js`、`service/automation/waits.rs`、`api/mcp/tools.rs`。
  - **`browser_click_at`、`browser_press_key` 的說明**：註明 Linux 是頁面腳本模擬（`isTrusted` 為 false），Windows 才是真實輸入；`tools.rs` 有測試固定這點，避免說明又被改回只寫「真的」。
  - **網址檢查**：`address.rs` 不再用「含 `://`」判斷有沒有協定，改成只看第一個 `://` 之前是不是合法的協定名稱（`has_explicit_scheme`），所以 `example.com/?next=https://a.b` 這類查詢字串裡帶網址的無協定網址不會被誤擋；有協定但不是 http／https 的照樣拒絕。
  - **除錯通道只存在於 debug 建置**：`WEB_SANDBOX_DEBUG`、測試頁面伺服器、沒有驗證的 `/__cmd` 通道、`WEB_SANDBOX_TRANSFER_FILE` 都用 `cfg(debug_assertions)` 包起來；release 建置忽略這個環境變數，`infra/fixture.rs` 不會編進執行檔。原因：避免正式版因為環境裡有這個變數就開本機連接埠或略過檔案對話框。代價：依賴這個變數的流程只能在 debug 建置跑。依據是原始碼，release 版沒有實際啟動驗證。影響範圍：`infra/debug.rs`、`main.rs`、`infra/fixture.rs`、`infra/mod.rs`、`api/host_transfer.rs`。
  - **匯出、匯入**：匯入檔的網站數量上限 200（`transfer::MAX_ORIGINS`）；進行中可取消（面板的「取消」或關閉面板，`cancel_transfer`），匯出要到最後才寫檔所以取消不留檔案；匯出檔不加密，明文警告在選檔與寫檔**之前**用原生確認框問，Linux 的確認框預設按鈕是「取消」。**未處理的缺口**：Windows 走 `rfd::MessageDialog`（`YesNo`），原始碼看不到預設按鈕設定，可能預設「是」，與 Linux 不同，只讀了原始碼、沒實測。影響範圍：`api/host_transfer.rs`、`service/transfer.rs`、`api/ipc.rs`、`api/host.rs`。
  - **設定面板輸入**：輸入法組字中（`isComposing` 或 `keyCode` 229）的 Enter／Esc 不當成面板指令；有未儲存的修改就先問「放棄未儲存的修改？」；新增草稿與匯出入進行中有「取消」。有單元測試，沒有在真實輸入法下實測。影響範圍：`web-sandbox-ui/src/views/OverlayView.vue`。
  - **建置腳本與鎖定檔**：`build.bat` 固定 Docker 映像的 Rust 版本並複製 `WebView2Loader.dll`，`pack.bat`／`unpack.bat` 可帶 zip 路徑參數，`Cargo.lock`、`package-lock.json` 納入版控（`.gitignore`）。批次檔只做了靜態核對，沒有在 Windows 執行。
- 決定（使用者）：`https://github.com/vkmouse/web-sandbox.git` 重開，新 repo 目前是空的；所有工作最後寫成**一個 commit** 重新推。commit 與 push 由最後一棒做；結果以 `git log` 與 `git ls-remote origin` 為準，文件不寫自己的 commit hash。
  - 影響：`06-review/progress-mcp.md` 任務表與交接筆記、`CHANGELOG.md` 提到的舊 commit hash（`fff70cd` 等）只對舊歷史有效，新 repo 查不到；它們留著是為了對照當時的內容，不是新 repo 的 commit。
- 原則：文件只寫實際驗證過的範圍。「未驗證」「沒實測」「只讀了原始碼」都明寫，不用「完成」帶過。

## 2026-12-21 commit 作者改為 vkmouse，推到 vkmouse/web-sandbox
- 決定（使用者要求）：全部 commit 的 author 與 committer 名稱、email 都改成 vkmouse；remote 設為 https://github.com/vkmouse/web-sandbox.git；推送用 `env -u GITHUB_TOKEN -u GH_TOKEN git push`
- 原因：專案要放在 vkmouse 的 repo。vkmouse 的 GitHub 帳號沒有公開 email，所以用 GitHub 的 noreply 格式 `33388935+vkmouse@users.noreply.github.com`（id 來自 GitHub 公開 API）；若要用真實 email，需要使用者另外提供
- 替代方案：只改之後的 commit；用真實 email
- 影響範圍：所有 commit hash 都變了，文件裡的 commit 欄位已同步更新；改寫前的歷史備份在開發容器的 `/tmp/web-sandbox-before-rewrite.bundle`（暫存目錄，重開機可能消失）；沒有改 git config

## 2026-12-21 MCP 的 T7 到 T10 實作方式
- 決定：使用者回覆「照你建議」，採用下列 Claude 的建議
  - Linux 沒有 CDP：按鍵與座標點擊用頁面腳本事件（`isTrusted` 為 false，有些網站會忽略），截圖用 WebKitGTK 的 `snapshot` 加 cairo 轉 PNG，長邊上限 1280。Windows 走 WebView2 CDP。
  - 第 13 題的細節：截圖與座標點擊遇到背景頁面，放進空的窗格，沒有空格就放使用者沒選取的最後一格，只有一格就用那一格；做完**不還原**。
  - 新增相依：`base64`；僅 Linux 用的 `webkit2gtk =2.0.2`（跟 wry 一致）、`cairo-rs`。
  - JavaScript 對話框：AI 操作期間覆寫 `alert`、`confirm`（取消）、`prompt`（沒輸入），訊息附在工具結果；沒有逐項比照參考專案。（2026-12-22 補充：這個說法只適用腳本動作；原生輸入改用 3 秒靜音視窗，`beforeunload` 攔不到，Windows 未驗證，見最上面一則。）
  - 單一實例：鎖住 `WEB_SANDBOX_WEBVIEWS_DIR\.lock`，一般模式與 `--mcp` 都適用；`run.bat` 只關命令列不含 `--mcp` 的實例。
  - 設定面板開著時，按鍵、截圖、座標點擊一律回「忙碌中」（V3 未驗）。
  - 先 commit 沒在 Windows 編譯過的 `native/windows.rs`，由使用者之後驗證。
- 原因：不用 CDP 的平台上做到可用；不新增跨平台抽象；風險集中在 `infra/native/`，換掉容易
- 替代方案：Linux 回「不支援」；截圖後還原窗格；對話框全部交給 AI 決定
- 影響範圍：`infra/native/`、`service/automation/keys.rs`、`infra/page_runtime/runtime.js`、`api/host.rs`、`infra/instance.rs`、`run.bat`、`Cargo.toml`

## 2026-12-21 MCP 頁面操作的實作方式（T5、T6）
- 決定：Claude 決定，使用者尚未確認（使用者指示直接做）
  - 結果走腳本回傳值，頁面 webview 不加 ipc handler
  - `page_runtime` 自己寫，只參考 webview-browser-mcp 的工具行為（該專案沒有授權檔）
  - 點擊與輸入用腳本事件；上一頁用 `history.back()`，兩個平台共用
  - 導覽類與動作類工具在同一頁有新操作時，舊的呼叫回錯誤
- 原因：不增加頁面的通道與平台專用程式碼
- 替代方案：加專用 ipc handler；用平台 API 或 CDP
- 影響範圍：`service/automation/`、`infra/page_runtime/`、`api/host_mcp.rs`

## 2026-12-21 MCP 管理工具的行為（T4）
- 決定（使用者同意 Claude 的建議）：`browser_select_page` 的 `pane` 超過版面格數時回錯誤；頁面已在別的窗格時搬過去、原格留空；設定面板開著時管理工具照常執行，只有匯出、匯入中回「忙碌中」（CDP 輸入與截圖遇到面板的行為留到 T7）。
- 原因：版面由 AI 明確呼叫 `browser_set_layout` 切換，避免意外改畫面；搬移與使用者點 bookmark 的行為一致。
- 替代方案：自動放大版面；面板開著時一律回忙碌中。
- 影響範圍：`service/workspace.rs`、`api/mcp/manage.rs`、`03-specs/spec-mcp.md`

## 2026-12-18 版面只有 1、2、4 三種，窗格固定不可調整
- 決定：使用者指定，已確認
- 原因：簡化介面，把最大空間留給頁面
- 替代方案：可拖曳調整寬高（使用者明確不需要）
- 影響範圍：`02-requirements/requirements.md`

## 2026-12-18 每個 profile 只有一個頁面，窗格沒有分頁列
- 決定：使用者指定，已確認；「每個 profile 只有一個頁面」已被 2026-12-20 的「窗格顯示 bookmark」取代，「窗格沒有分頁列」仍有效
- 原因：最大化頁面可用空間，網址列只保留 24px
- 替代方案：每個窗格有分頁列
- 影響範圍：`02-requirements/requirements.md`

## 2026-12-18 配色沿用 VS Code Dark+
- 決定：使用者指定，已確認
- 原因：與使用者熟悉的 VS Code 一致
- 替代方案：自訂配色
- 影響範圍：`04-assets/index.html` 的 CSS 變數

## 2026-12-18 左側 bar 列出 bookmark，profile 只有名稱
- 決定：使用者指定，已確認
- 原因：bookmark 有名稱、網址、所屬 profile；profile 只有名稱
- 替代方案：左側 bar 列出 profile（舊版原型）
- 影響範圍：`02-requirements/requirements.md`、`04-assets/index.html`（原型尚未更新）

## 2026-12-18 刪除 profile 與 bookmark 都要確認，且都要驗證輸入
- 決定：使用者指定，已確認
- 原因：刪除 profile 會連同底下 bookmark 一併刪除，需提示數量；bookmark 刪除同樣要求確認
- 替代方案：bookmark 刪除不需確認（已否決）；有 bookmark 的 profile 不能刪（未採用）
- 影響範圍：`02-requirements/requirements.md`

## 2026-12-18 介面用前端網頁技術，資料與驗證放在 Rust
- 決定：Claude 建議，使用者尚未明確確認
- 原因：可沿用現有原型，表單與選單開發快，驗證規則只實作一份
- 替代方案：全部用 Rust 繪圖介面
- 影響範圍：`03-specs/spec-architecture.md`；需先以 Rust 原型驗證 webview 疊圖與 profile 隔離
- 更新（2026-12-18）：Linux 原型已驗證可行（profile 隔離、多 webview、疊圖、頁面無指令通道），見下一筆與 `06-review/review-2026-12-18.md`。Windows 尚未驗證，使用者仍未明確確認此決策。

## 2026-12-18 彈出的表單與選單用整個視窗大小的透明 overlay webview
- 決定：Claude 依原型驗證結果建議，使用者尚未明確確認
- 原因：在 Linux（WebKitGTK）實測，透明 overlay 能蓋在所有頁面 webview 之上並有遮罩，表單、Profiles 清單都能用同一套前端畫面，不必用原生對話框或獨立小視窗
- 替代方案：確認對話框與右鍵選單用原生元件、表單用獨立小視窗（原規格的第一階段建議，未採用）；彈出時暫時隱藏頁面（不建議）
- 影響範圍：`03-specs/spec-architecture.md`；限制：新增 profile 時新 webview 會疊到 overlay 之上，需把 overlay 拉回最上層，尚未實測；Windows 的透明與疊放未驗證，若 Windows 不可行要回頭採用替代方案

## 2026-12-18 指令依來源限制，頁面 webview 沒有指令通道
- 決定：Claude 建議並已在原型實作，使用者尚未明確確認
- 原因：網頁內容不可信。shell 只能送版面與開啟類指令，overlay 只能送儲存、確認、刪除類指令，頁面 webview 不設 ipc handler，由 Rust 端檢查來源
- 替代方案：所有 webview 共用同一個指令通道（讓頁面有機會觸發刪除等指令，未採用）
- 影響範圍：`03-specs/spec-architecture.md`；已在 Linux 實測頁面送出的指令 Rust 收不到

## 2026-12-18 Linux 上自己擺放 webview，不使用 wry 的 set_bounds
- 決定：Claude 決定並已修正原型，屬於技術實作細節
- 原因：wry 在 `gtk::Fixed` 裡的 `set_bounds` 只做 `size_allocate`，不更新 Fixed 記住的位置；隱藏中的 widget 改 `set_size_request` 又不會清掉尺寸快取。實測造成頁面顯示在錯的窗格，並把視窗從 700 撐到 1014 高
- 替代方案：繼續用 `set_bounds`（實測有問題）；改用 `fixed.move_` 加 `set_size_request` 加 `queue_resize()` 並先顯示再擺放（採用）
- 影響範圍：`rust-vue-example-app/src/api/host.rs` 的 `Container::place()`；Windows 維持 `set_bounds`，行為尚未驗證

## 2026-12-18 F11 切換整個視窗的全螢幕
- 決定：快捷鍵 F11 由使用者指定（先說 F12，隨後更正為 F11）；「只切視窗全螢幕、左側 bar 與狀態列維持顯示、300ms 防彈跳」是 Claude 的假設，使用者尚未確認
- 原因：使用者要求全螢幕功能，未說明全螢幕時介面如何處理；先做最小的版本。防彈跳是因為實測按一次會收到兩次「按下」
- 替代方案：全螢幕時隱藏左側 bar 與狀態列、只讓頁面全螢幕、把選取的窗格放大到整個視窗（皆未採用，見 `06-review/open-questions.md` 第 9 題）
- 影響範圍：`02-requirements/requirements.md`、`07-prototype/rust-vue-example-app/src/main.rs`、`api/host.rs`

## 2026-12-18 原型原始碼放進 handoff/07-prototype
- 決定：使用者指定放進 handoff；資料夾名稱與位置由 Claude 決定，並更新 README 的結構定義
- 原因：讓接手的人不需要連到遠端就能取得原型
- 替代方案：放在 `04-assets/`（該資料夾定義為素材與資料檔，原始碼不太合適）
- 影響範圍：`README.md`、`07-prototype/`；這份是快照，不含編譯產物，之後與遠端的 `multi-profile-poc/` 可能分岔

## 2026-12-20 窗格顯示 bookmark，profile 只決定瀏覽資料
- 決定：使用者指定，已確認
- 原因：使用者要的是「挑 bookmark 放進窗格」，profile 只是 bookmark 開啟時用哪一組 cookie 與登入狀態
- 替代方案：窗格對應 profile、bookmark 只是載入網址的捷徑（原型做法，取代）
- 影響範圍：`02-requirements/requirements.md`、`service/workspace.rs`、`api/host.rs`、前端 `ShellView.vue`；同一個 profile 的 bookmark 共用同一個 WebContext，尚未實測登入是否真的共用

## 2026-12-20 操作方式：先選窗格，再點左側 bookmark
- 決定：使用者確認（Claude 提出三種做法：先選窗格再點、拖曳、窗格上的切換器；採第一種）
- 原因：最單純；拖曳在原生 WebView 上放不下去，切換器要多做一個清單 UI
- 替代方案：拖曳、窗格網址列旁的切換器（之後視需要再補）
- 影響範圍：`Workspace::open_bookmark`

## 2026-12-20 同一個 bookmark 只有一份頁面，不是在窗格就是在背景
- 決定：使用者指定，已確認
- 原因：避免同一頁面兩個實例；背景保留登入與頁面狀態
- 行為：已在窗格 → 跳過去並選取、不重新載入；在背景或第一次 → 放進選取的窗格，原內容退背景；第一次點才建立頁面
- 替代方案：已顯示時在選取的窗格再開一份（未採用）
- 影響範圍：沒有一鍵回首頁的方法，見 `06-review/open-questions.md` 第 10 題

## 2026-12-20 網址列只顯示網址；手動換網址後仍算原本的 bookmark
- 決定：使用者指定，已確認
- 原因：保持簡單。bookmark 存的網址等於首頁，頁面實際在哪是暫時的
- 影響範圍：`ShellView.vue`（網址列不放名稱與 profile）、狀態列左側留空

## 2026-12-20 管理改從左側 `+` 進入，兩個分頁；移除右鍵選單與狀態列 Profiles
- 決定：使用者指定，已確認
- 原因：把 bookmark 與 profile 的新增、編輯、刪除整合在同一處
- Claude 補的細節（未經使用者確認）：表單與確認框取消／Esc 退回管理視窗，管理視窗本身才關閉；新增 bookmark 後回到清單，不自動打開頁面
- 影響範圍：`Overlay::Manage`、`OverlayView.vue`、指令 `open_manage`（取代 `open_bookmark_menu`、`open_profiles`）

## 2026-12-20 刪除 profile 維持連同 bookmark 一併刪除
- 決定：使用者確認（Claude 提出「有 bookmark 的 profile 不能刪」，使用者選擇維持現況）
- 原因：維持現有行為，刪除前需確認
- 影響範圍：刪除時一併關掉底下 bookmark 的頁面並釋放該 profile 的瀏覽資料（資料夾內容不會從磁碟刪除）；版面格數不變（取代原本「自動縮小」）

## 2026-12-20 縮小版面時，被拿掉的窗格裡的 bookmark 退到背景
- 決定：Claude 假設，使用者尚未確認
- 原因：維持「不是在窗格就是在背景」的規則，最簡單
- 替代方案：記住各窗格的內容，放大時還原（見 `06-review/open-questions.md` 第 6 題）
- 影響範圍：`Workspace::set_layout`

## 2026-12-21 點別格的 bookmark 會搬到選取窗格，並標示運行狀態
- 決定：使用者指定
- 行為：原窗格變空白、不交換；原本在選取窗格的 bookmark 退到背景。選取窗格的網址列換背景色
- Claude 補的細節（未經使用者確認）：背景運行用右下角綠點表示
- 取代：2026-12-20「已在窗格就跳過去」
- 影響範圍：`Workspace::open_bookmark`、snapshot 的 `loaded`、`ShellView.vue`

## 2026-12-22 選取窗格改用淡邊框
- 決定：使用者指定
- 行為：選取窗格 1px 淡邊框，移除網址列上緣藍條；未選取窗格略暗
- Claude 補的細節（未經使用者確認）：邊框色 `#505050`；「略暗」只調網址列文字與空窗格提示，不蓋網頁內容；頁面在左、右、下各內縮 1px；只有一格時也顯示邊框
- 取代：上緣藍色指示條、2026-12-21 的「選取窗格的網址列換背景色」
- 影響範圍：`layout::page_rect`、`ShellView.vue`、`style.css`

## 2026-12-23 側邊欄顯示別名，移除短標籤推導
- 決定：使用者指定
- 行為：摺疊與展開都顯示 DB 的別名；空別名顯示完整名稱，不推導、不取開頭
- Claude 補的細節（未經使用者確認）：色塊 42×36、10px、最多 3 行；摺疊時按鈕高 44→52px；展開時色塊下方列 profile
- 取代：2026-12-22「摺疊側邊欄用短標籤區分 bookmark」
- 影響範圍：`ShellView.vue`、刪除 `core/shortLabel.ts`

## 2026-12-22 摺疊側邊欄用短標籤區分 bookmark
- 決定：使用者指定（短標籤，不用顏色點）
- 行為：摺疊時圖示顯示由名稱推導的短標籤；展開時不變
- Claude 補的細節（未經使用者確認）：多種服務時加服務小字；撞名處理順序；圖示改 36×32 圓角方形、bar 維持 48px；窗格編號與綠點移到角落；不做可設定欄位
- 影響範圍：`core/shortLabel.ts`、`ShellView.vue`

## 2026-12-21 Profile 匯出匯入使用跨平台 JSON，不複製瀏覽資料夾
- 決定：需求（跨電腦、跨 OS 可還原）由使用者指定；以下做法是 Claude 決定，使用者尚未確認
- 內容：bookmark、cookie、各網站的 localStorage。匯入一律建立新 profile，同名加序號
- 原因：WebKitGTK 與 WebView2 的資料夾格式不同，Windows 的 cookie 還綁定本機
- 限制：不含 IndexedDB、Service Worker、快取；只含 bookmark 與已開頁面所在網站的 localStorage；session cookie 在程式關閉後失效；檔案未加密
- 影響範圍：新增相依套件 `rfd`（系統檔案對話框）；指令 `export_profile`、`import_profile`

## 2026-12-21 右鍵點 bookmark 關閉頁面
- 決定：使用者指定右鍵關閉
- Claude 補的細節（未經使用者確認）：不跳選單，右鍵直接關閉；窗格變空白，bookmark 與登入資料保留
- 原因：48px 側欄放不下選單，超出側欄的部分會被網頁蓋住
- 影響範圍：指令 `close_bookmark`、`ShellView.vue`

## 2026-12-21 刪除 profile 一併刪除瀏覽資料夾
- 決定：使用者指定
- Claude 補的細節（未經使用者確認）：刪不掉時留下 `<data_dir>.delete`，下次啟動補刪
- 取代：2026-12-20「資料夾內容不會從磁碟刪除」
- 影響範圍：`service/cleanup.rs`、`Host`、刪除確認框文字

## 2026-12-21 資料改存 SQLite，路徑改由兩個環境變數指定
- 決定：使用者指定。資料庫檔用 `WEB_SANDBOX_DB_PATH`、各 profile 瀏覽資料夾用 `WEB_SANDBOX_WEBVIEWS_DIR`，取代 `WEB_SANDBOX_DATA_DIR`；資料表結構（profiles、bookmarks 與外鍵）照使用者給的定義
- Claude 補的細節（未經使用者確認）：兩個環境變數都必填、沒有 fallback（沿用先前做法）；相對路徑會轉成絕對路徑；id 仍由程式配發，bookmark 與 profile 共用同一組不重複的編號，行為與以前相同；用 `PRAGMA user_version` 記錄「已初始化」，所以 profile 全刪光後不會再塞回預設資料；資料庫損毀時改名為 `.corrupt` 備份再重建
- 原因：資料多了以後比單一 JSON 檔容易查詢，也不會因寫到一半當機留下壞檔
- 替代方案：維持 state.json；或讓 SQLite 自己配發 profile 與 bookmark 各自的 id（前端與測試都要跟著改）
- 影響範圍：`service/store.rs`、`api/host.rs`、`main.rs`、`run.bat`、`README.md`；新增相依套件 `rusqlite`（bundled，連 SQLite 編進執行檔）。舊的 state.json 與 `data\<uuid>` 資料夾不會自動搬到新位置，要保留請自行移動

## 2026-12-21 新增 MCP 功能，以 bookmark 為操作單位
- 決定：使用者指定要新增 MCP，含參考專案的 13 個 browser_* 工具，以及列出與選擇 profile、視窗的功能
- Claude 建議（使用者尚未逐項確認）：用 `list_profiles`、`list_pages`、`select_page`、`set_layout` 4 個工具；AI 的目標頁面與使用者選取的窗格分開；走 stdio；第一版不提供刪除與匯出匯入
- 原因：窗格顯示的是 bookmark，profile 沒有自己的頁面
- 替代方案：以 profile 開臨時頁面；本機 HTTP 連到已開啟的程式
- 影響範圍：`02-requirements/requirements-mcp.md`、`03-specs/spec-mcp.md`

## 2026-12-21 確認 MCP 第 12 到 17 題（T1）
- 決定（使用者確認）：
  - 第 12 題：`--mcp` 走 stdio，由 MCP client 啟動程式；不接到已開啟的程式。
  - 第 16 題：第一版不需要上傳、下載、新增 bookmark。使用者只回答「NO」，Claude 解讀為這三項都不需要；「AI 實際要做哪些事」使用者沒有另外列出，沿用需求文件的 13 個沿用工具加 4 個管理工具。
- 決定（使用者回覆「其他照建議」，即採用 Claude 的建議）：
  - 第 13 題：截圖與座標點擊遇到背景頁面時，自動放進窗格。放進哪一格、做完要不要還原，T7 實作時再定；仍要先看 V2 驗證結果，V2 若證明背景頁面可直接截圖，則不需放進窗格。
  - 第 14 題：開新分頁的連結在原頁面開啟（依賴 `window.opener` 的彈出登入可能失效）。
  - 第 15 題：不建 bookmark、用某 profile 開臨時網址（`browser_open_page`），留到第二版。
  - 第 17 題：「選擇視窗」指窗格與背景頁面；不提供獨立的 `browser_select_profile`，選 profile 用 `browser_list_pages` 的 `profile_id` 篩選，再 `browser_select_page`。
- 原因：照需求文件與規格書的建議；第一版範圍越小，越快用 Windows 實機驗證
- 替代方案：接到已開啟的程式（需本機 HTTP 或 named pipe 加認證）；獨立的選 profile 工具；第一版就做臨時網址
- 影響範圍：`02-requirements/requirements-mcp.md`、`03-specs/spec-mcp.md`、`06-review/open-questions.md`

## 2026-12-21 T3 不必等 V1 的 Windows 驗證
- 決定：使用者指定。T3（MCP 骨架）的前置只留 T1，不再等 V1；Windows 驗證由使用者自己之後做
- 原因：使用者不需要先在 Windows 驗過才開工
- 風險：若 V1 失敗（`windows_subsystem = "windows"` 的執行檔由 MCP client 啟動時 stdio 不正常），連線方式要回頭改，T3 的 stdio 部分可能要重做
- 替代方案：維持 T3 等 V1（未採用）
- 影響範圍：`06-review/progress-mcp.md` 的 T3 前置、`03-specs/spec-mcp.md` 的 V1

## 2026-12-21 所有任務都不等 Windows 驗證
- 決定：使用者指定。V1、V2、V3 與驗收條件 8 都由使用者之後自己在 Windows 驗證，不再是任何任務的前置或完成條件（取代同日「T3 不必等 V1 的 Windows 驗證」）
- 原因：使用者不要被 Windows 環境卡住開發
- Claude 補的做法（未經使用者確認）：T7 的背景頁面截圖與座標點擊，先照第 13 題「自動放進窗格」處理；V3 沒驗證前，overlay 開啟時 CDP 工具回「忙碌中」
- 風險：V1 失敗要回頭改連線方式；V2、V3 的假設可能不成立；Linux 沒有 CDP，T7 在 Linux 要另找做法或回報不支援，開工前要決定
- 替代方案：維持 T2、T3、T7、T10 等 Windows 驗證（未採用）
- 影響範圍：`06-review/progress-mcp.md`（T2、T3、T7、T10）、`02-requirements/requirements-mcp.md`（驗收條件 8）、`03-specs/spec-mcp.md`

## 2026-12-21 MCP 骨架（T3）的實作決定
- 決定：Claude 決定，屬於技術細節，使用者尚未確認
  - 不使用 tokio：MCP 用標準函式庫執行緒（讀 stdin 一個、寫 stdout 一個、每個 request 一個），工具呼叫用 `std::sync::mpsc` 等主執行緒回覆（預設上限 90 秒）。取代 `spec-mcp.md` 原本寫的 tokio
  - `serverInfo.name` 是 `web-sandbox`；`initialize` 回 client 要求的協定版本；只提供 tools
  - `--vision` 沒有 `--mcp` 時直接結束（結束碼 2）；其他不認得的參數照舊忽略
  - 沒開 `--vision` 時，`browser_screenshot`、`browser_click_at` 不列出，呼叫時回協定錯誤「未知的工具」
  - T3 階段所有工具都回 `isError`「尚未實作」
- 原因：少一個相依套件、跨編譯到 Windows 更簡單；目前沒有需要非同步的地方
- 替代方案：tokio（原規格書）。若 T5 起需要大量並行等待，再回頭評估
- 影響範圍：`web-sandbox-app/src/api/mcp/`、`api/host_mcp.rs`、`api/ipc.rs`（`UserEvent::Mcp`、`McpClosed`）、`main.rs`、`03-specs/spec-mcp.md`

## 2026-12-23 網址列可輸入網址
- 決定：使用者指定點網址列輸入、Enter 前往
- Claude 補的細節（未經使用者確認）：網址規則沿用 `address::normalize`；無效輸入留在編輯狀態並顯示錯誤；失焦（含切到別的程式）一律放棄輸入；空窗格只開剛好一個相同網址的 bookmark；Ctrl+Tab、Ctrl+W 仍由原生層攔截，切走或關閉頁面時取消編輯
- 原因：頁面一定屬於某個 bookmark（決定 profile），空窗格沒有可用的 profile
- 替代方案：空窗格用某個 profile 開臨時頁面（要改頁面以 bookmark id 為鍵的架構）
- 影響範圍：`ShellView.vue`、`core/address.ts`、`api/ipc.rs`、`service/workspace.rs`

## 2026-12-23 bookmark 排序
- 決定：使用者指定展開時用把手拖曳、放開寫入資料庫，Alt+↑/↓ 輔助，摺疊時只顯示
- Claude 補的細節（未經使用者確認）：匯出檔不加 `sort_order`，以陣列順序表示（版本不變、舊檔可匯入）；Alt+↑/↓ 作用在有鍵盤焦點的 bookmark（沒有則為選取中的），只在側邊欄有原生焦點且展開時收得到；點把手可取得焦點而不開啟頁面
- 影響範圍：`service/store.rs`、`api/ipc.rs`、`ShellView.vue`、`composables/useReorder.ts`
