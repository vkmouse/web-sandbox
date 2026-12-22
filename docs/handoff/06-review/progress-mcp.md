# MCP 開發進度

- 狀態：草稿
- 版本：v1
- 更新日期：2026-12-22
- 負責人：

交接時先讀本檔。需求在 `02-requirements/requirements-mcp.md`，設計在 `03-specs/spec-mcp.md`。

## 目前位置

T1、T3 到 T10 的程式都已完成（Linux 驗證；下表與下面的 commit hash 是**舊歷史**的，見「repo 重開」），T2 完成讀碼可得的部分。`--mcp` 可用的工具：4 個管理工具，加上 `navigate`、`go_back`、`reload`、`snapshot`、`find`、`get_text`、`click`、`type_text`、`scroll`、`wait_for`、`press_key`，共 15 個工具；`--vision` 再加 `screenshot`、`click_at`，共 17 個（`api/mcp/tools.rs` 的測試固定這兩個數字）。開新分頁改在原頁面開、同一份資料只能開一個程式、`run.bat` 不再關掉 MCP 啟動的實例。

**對話框「不卡住」有範圍**：腳本動作與 Linux 的原生輸入已處理；Windows 路徑（CDP）改用 3 秒靜音視窗但**未驗證**；`beforeunload` 攔不到，工具會等到 30 秒上限才回錯誤。詳見 `03-specs/spec-mcp.md`「其他行為」。

**2026-12-22 現況（Linux 開發容器，這輪實跑）**：`cargo test` 193 項通過；`npm test` 119 項通過（4 個測試檔）。`cargo check --release --locked` 通過、沒有警告（最後一棒在 commit 前實跑）。端對端腳本 `04-assets/mcp-e2e.py`、`mcp-e2e-mouse.py` 這輪沒有重跑，下面 2026-12-21 的 18 項、8 項結果是當時的。

**repo 重開**（使用者決定）：remote `origin` 指向 `https://github.com/vkmouse/web-sandbox.git`，新 repo 目前是空的；所有工作寫成**一個 commit** 重新推，沒有保留舊歷史。這個 commit 是新 repo 的第一個也是唯一的 commit，hash 以 `git log -1` 為準，是否已推上去以 `git ls-remote origin` 為準（文件不寫自己的 hash）。**舊 commit hash（`fff70cd`、`b0b7f6f` 等）只對舊歷史有效**，新 repo 查不到。

**沒有可接的開發任務**，剩下：使用者自己做的 Windows 驗證、下面「未驗證與已知限制」。**所有任務都不等 Windows**（使用者決定）：V1、V2、V3 與驗收條件 8 由使用者之後自己驗。

## 怎麼接手

1. 挑一個「未開始」且前置已完成的項目，填上負責人，狀態改「進行中」，先 commit 這一行，避免兩人做同一項。
2. 完成時狀態改「完成」，填 commit，並照 `README.md` 更新 `CHANGELOG.md`。
3. 中途交出或卡住時，在「交接筆記」寫下做到哪、下一步、卡在哪。

狀態只用：未開始、進行中、完成、卡住。

## 任務

| 編號 | 內容 | 前置 | 完成標準 | 狀態 | 負責人 | commit |
|---|---|---|---|---|---|---|
| T0 | commit 現有未提交的修改與本批文件，設定 git remote | 無 | 其他人拉得到 | 完成於最後一棒（remote 指向 `vkmouse/web-sandbox`，全部內容是單一 commit；「其他人拉得到」以 `git ls-remote origin` 能看到 `main` 為準） | Claude | 3935246、6035ce2（舊歷史，新 repo 沒有） |
| T1 | 確認 `open-questions.md` 的 MCP 問題 | 無 | 決定寫進 `DECISIONS.md` | 完成 | Claude | 6035ce2 |
| T2 | 驗證 V1、V2、V3 | 無（不再等 T0） | 結果寫回 `spec-mcp.md` | 完成（只做讀碼可得的部分；Windows 實機驗證由使用者自己做，不擋任何任務） | Claude | |
| T3 | MCP 骨架：`--mcp`、stdio、工具清單、`UserEvent::Mcp` | T1（V1 不再是前置，見 `DECISIONS.md` 2026-12-21） | client 能列出工具；stdout 只有協定 | 完成 | Claude | eab8b21 |
| T4 | 目標頁面與 4 個管理工具 | T3 | 驗收條件 3、4；`workspace.rs` 有單元測試 | 完成 | Claude | a2e16c9 |
| T5 | page runtime：`snapshot`、`find`、`get_text`、`click`、`type_text`、`scroll`、`wait_for` | T4 | 對測試頁面可用；頁面無法送 `Cmd` | 完成 | Claude | b0b7f6f |
| T6 | `navigate`、`go_back`、`reload` 與等待載入 | T4 | 驗收條件 5 | 完成 | Claude | b0b7f6f |
| T7 | CDP：`press_key`、`screenshot`、`click_at`、`--vision` | T4（V2 不再是前置） | 程式寫完；Windows 實機驗證由使用者之後做，不擋 | 完成（Linux 驗證；Windows 程式 `infra/native/windows.rs` 未編譯、未實測） | Claude | fff70cd |
| T8 | 開新視窗與 JavaScript 對話框 | T5 | 不會卡住工具呼叫 | 完成（Linux 驗證；2026-12-22 補強原生輸入的對話框，Windows 路徑未驗證，`beforeunload` 攔不到） | Claude | fff70cd |
| T9 | 單一實例與 `run.bat` 衝突 | T3 | 不會誤關或共用資料夾 | 完成（鎖在 Linux 驗證；`run.bat` 的 PowerShell 篩選沒在 Windows 跑過） | Claude | fff70cd |
| T10 | 端對端測試、Windows 實機驗收、更新 `web-sandbox/README.md` | T5 到 T9 | 驗收條件 1 到 7 通過；條件 8（Windows 實機）由使用者自己驗，不擋 | 完成（Linux 驗證，條件 1 到 7 通過） | Claude | fff70cd |

## 未驗證與已知限制（2026-12-22）

**Windows（全部未實測，使用者之後自己驗，不擋任何任務）**
- `infra/native/windows.rs`（CDP 按鍵、點擊、截圖）：沒編譯過，容器沒有 mingw。
- 原生輸入的對話框處理在 Windows 的實際效果：靜音視窗（3 秒）是否涵蓋 CDP 送出的輸入所觸發的對話框，沒驗證。
- 匯出前確認框 `native_confirm`：非 Linux 用 `rfd::MessageDialog`（`YesNo`），只讀了 `rfd` 0.15.4 的原始碼；沒設預設按鈕，可能預設「是」，與 Linux 預設「取消」不同，**還沒處理**。
- 批次檔 `build.bat`、`pack.bat`、`unpack.bat`、`run.bat`：只做了靜態核對，沒有執行。
- V1（`windows_subsystem` 的 stdio）、V3（overlay 開啟時的 CDP 行為）、驗收條件 8。

**不分平台的限制**
- `beforeunload` 攔不到；視窗外才非同步跳出的對話框攔不到。這些情況工具等到 30 秒上限才回錯誤。
- release 建置忽略 `WEB_SANDBOX_DEBUG`（debug 通道只在 debug 建置存在），依賴它的流程只能在 debug 建置跑；release 版沒有實際啟動驗證。
- 匯入檔最多 200 個網站（origin），每站最多等 15 秒；進行中可取消，匯出要到最後才寫檔。匯出檔不加密，警告在選檔與寫檔之前。
- 輸入法組字、未儲存草稿確認、取消按鈕：有單元測試，沒有在真實輸入法下實測。
- 沒有用真的 MCP client（例如 Claude Code）連線測過；端對端腳本這輪沒重跑。

**之前 review 提過、這輪沒處理的項目**（程式現況，我 2026-12-22 用 `grep` 確認還在；沒有逐項追蹤其他已修的項目）：
- `browser_screenshot`、`browser_click_at` 在驗證截圖是否存在、座標是否合法**之前**就先 `reveal_target`（`api/mcp/manage.rs`），被拒絕的呼叫也會重排窗格。
- `waits.rs` 的 `begin` 先取代同頁進行中的工作，之後才檢查 `ClickAt` 的截圖與座標，所以無效的 click_at 也會打斷同頁進行中的導覽。
- `runtime.js` 的 `window.__wsAuto` 是固定名稱，網頁可以預先定義來偽造結果（工具結果本來就當不可信資料，但 `check_click` 等檢查也會被繞過）。
- 其餘較小的項目（`find` 會比對 `[12] button` 這類前綴、參數驗證與 clamp 不一致等）未逐項重查，以程式為準。

## 開工基準（2026-12-21，Linux 開發容器；歷史數字，現況見上面「目前位置」）

- `web-sandbox-ui`：`npm test` 95 項通過。
- `web-sandbox-app`：`cargo test` 124 項通過（T3 完成後 149 項，多出 25 項是 MCP 的；T4 完成後 161 項，T5、T6 完成後 173 項）。cargo 在 `~/.cargo/bin`，非互動 shell 的 PATH 可能找不到。
- Windows 建置與實機：本次未執行。

## 交接筆記

（新的寫在最上面：日期、任務編號、做到哪、下一步）

- 2026-12-22 review 後修正與文件如實化（Claude 與其他帳號分工；使用者同意照 review 修改）：程式修正已由各帳號完成並互相複核，這一筆只記我做的文件部分。我改了 `spec-mcp.md`、`DECISIONS.md`、`progress-mcp.md`、`CHANGELOG.md`，把 Windows 路徑、`beforeunload`、release 忽略 `WEB_SANDBOX_DEBUG`、匯入 200 個網站上限與可取消、匯出明文警告在寫檔前、輸入法與草稿與取消按鈕，都寫成實際範圍。我自己跑過：`cargo test` 193 項、`npm test` 119 項通過；我自己讀過：`host_transfer.rs`、`debug.rs`、`main.rs`、批次檔 diff、`rfd` 0.15.4 的 Windows 訊息對話框原始碼。我**沒跑**：端對端腳本、任何 Windows 程式、真的 MCP client（`cargo check --release` 由最後一棒實跑，無警告）；也沒動 `README.md`（它另有未提交的修改，沒有核對與程式是否一致）。下一步：上面「未驗證與已知限制」列出的 Windows 項目與 review 殘留項目還沒處理。

- 2026-12-21 T7 到 T10（Claude，接手上一輪未提交的修改，使用者同意照建議）：程式與文件完成，程式 commit `fff70cd`、文件另一個 commit。新增 `service/automation/keys.rs`、`infra/native/`（Linux 用 WebKitGTK 截圖、腳本模擬按鍵與點擊；Windows 用 WebView2 CDP）、`infra/instance.rs`；`host.rs` 加 `--mcp` 時的新分頁處理；`runtime.js` 在 AI 操作期間覆寫 `alert`、`confirm`、`prompt`；`run.bat` 只關非 `--mcp` 的實例；`web-sandbox/README.md` 重寫過時敘述並加 MCP 一節；新增 `04-assets/mcp-e2e.py`（我修掉了它用過期 ref 的錯）。驗證：`cargo test` 177 項、`npm test` 95 項通過、編譯沒有警告；`DISPLAY=:1` 跑 `mcp-e2e.py` 18 項全過（涵蓋驗收條件 1、2、4、5、6（條件 3 見下一句），以及按鍵、截圖、座標點擊、對話框、新分頁、背景頁面截圖、單一實例）。**沒測**：Windows（`native/windows.rs` 沒編譯過，容器沒有 mingw；`run.bat` 的 PowerShell 沒執行過）、真的 MCP client、`--vision` 在 Windows 的 CDP、overlay 開啟時的 CDP 行為（V3，目前一律回「忙碌中」）。**驗收條件 3**（AI 操作時使用者點別格，目標不變）另外用 `04-assets/mcp-e2e-mouse.py` 驗過：經 x11vnc（6080 的 noVNC 同一個來源）送真實滑鼠事件到 `:1`，8 項全過。**行為變更**：單一實例鎖不分 `--mcp`，一般模式第二個程式也會因同一份資料被鎖而結束（驗收條件 7 的「行為與現在相同」除此之外成立）。`run.bat` 偵測到有 MCP 實例佔著資料時，不會關它，新程式啟動失敗的原因會顯示出來，但後面的 `tasklist` 檢查會因為 MCP 實例還在而誤以為啟動成功。下一步：T0 要 remote 網址（還沒有，所以沒 push）；Windows 驗證 V1、V2（CDP）、V3、條件 8 由使用者做，結果寫回 `spec-mcp.md`。

- 2026-12-21 T5、T6（Claude，使用者指示直接接著做）：完成，commit `b0b7f6f`（兩者共用等待機制，合成一個 commit；T5 沒有另外 commit 認領）。新增 `service/automation/`（`address.rs`、`waits.rs`）、`infra/page_runtime/`（`runtime.js`、`mod.rs`）。驗證：`cargo test` 173 項通過、沒有警告；Linux 真實 WebView（`DISPLAY=:1`）對本機測試網頁走過前景與背景頁面的導覽、snapshot、輸入、選單、點擊、等待、尋找、捲動、送出表單、SPA 換網址、慢回應（5 秒）。`about:blank` 失敗判斷是走完後才加的，只有單元測試與單獨重測。**沒測**：Windows、真的 MCP client、真實網站。**已知限制**：跨網域 iframe 與 closed shadow DOM 讀不到；點擊與輸入是腳本事件（`isTrusted` 為 false），有些網站會忽略；`alert` 之類的對話框會讓工具等到逾時（T8）；Windows 上載入失敗可能仍回報成功。下一步：T7（要先決定 Linux 沒有 CDP 時怎麼辦；本開發容器沒有 mingw，Windows 專用程式碼無法編譯檢查）、T8、T9。

- 2026-12-21 T4（Claude）：完成，commit `a2e16c9`（認領 `44110b2`）。`Workspace` 加 `mcp_target`、`select_page`、`page_list`、`profile_list`；新增 `src/api/mcp/manage.rs`（參數檢查與分派）；`host_mcp.rs` 套用 `Effects`。行為決定見 `DECISIONS.md`「MCP 管理工具的行為」。驗證：`cargo test` 161 項通過、沒有警告；Linux 真實執行檔（`DISPLAY=:1`、`WEB_SANDBOX_DEBUG`、暫存資料庫）以 JSON-RPC 呼叫 4 個管理工具與「沒選目標／有目標」的 `browser_snapshot`，結果符合預期、stdout 只有協定、stdin 關閉後 exit 0。**沒測**：`npm test`（沒改前端）、Windows、真的 MCP client、用滑鼠操作時目標不變（只有單元測試）、設定面板開著時新建頁面的焦點、Windows 上新建 WebView 是否搶走焦點（若搶走，`PageFocus` 只在頁面位於窗格時改選取窗格，需實機確認）。下一步：T5 到 T7 的工具在 `manage.rs` 最後一個分支接上，需要 WebView 的部分要回到 `host_mcp.rs` 處理（非同步回覆要保留 `call.reply`）。

- 2026-12-21 T3（Claude）：完成，commit `eab8b21`。新增 `src/api/mcp/{mod,stdio,tools}.rs`、`src/api/host_mcp.rs`；`UserEvent` 加 `Mcp(McpCall)`、`McpClosed`；`main.rs` 解析 `--mcp`、`--vision`。**沒有新增相依套件**（沒有用 tokio，見 `DECISIONS.md`）。驗證：`cargo test` 149 項、`npm test` 95 項通過；用真實執行檔（Linux，`DISPLAY=:1`）餵 JSON-RPC：stdout 只有協定、`tools/list` 15 個（加 `--vision` 17 個）、沒開 vision 時呼叫 `browser_screenshot` 回協定錯誤、工具呼叫回 `isError`「尚未實作」、stdin 關閉後程式自己結束（exit 0）；不加 `--mcp` 時正常啟動且 stdout 沒有輸出。**沒測**：Windows（V1 由使用者驗）、`--vision` 的實機呼叫、真的 MCP client（例如 Claude Code）連線。下一步 T4：在 `Workspace` 加 `mcp_target` 與「不搶焦點」的開頁方法，接上 `browser_list_profiles`、`browser_list_pages`、`browser_select_page`、`browser_set_layout`，入口在 `api/host_mcp.rs` 的 `on_mcp`；匯出入進行中（`Host.job`）要回「忙碌中」。

- 2026-12-21 全部任務（Claude）：使用者指示所有等 Windows 的前置都拿掉，已改文件：T2 改為完成（只做讀碼部分）、T3 前置只留 T1、T7 前置只留 T4、T10 的完成標準不含 Windows 實機（驗收條件 8 由使用者自己驗）。風險：(1) V1 若失敗，連線方式要回頭改，stdio 集中寫在 `src/api/mcp/stdio.rs`；(2) V2、V3 未驗，T7 在背景頁面做截圖與座標點擊時，先照第 13 題的決定「自動放進窗格」，不假設隱藏頁面可截圖；(3) WebKitGTK 沒有 CDP，T7 在 Linux 要另找做法或回報不支援，開工前要先決定。

- 2026-12-21 T3（Claude）：使用者指示 T3 不必等 Windows 驗證 V1，已改文件：T3 前置只留 T1。風險仍在：若使用者之後驗出 `windows_subsystem = "windows"` 的執行檔由 client 啟動時 stdio 不正常，要回頭改連線方式（例如 Windows 上改成連接 console 或用別的啟動方式）；T3 的 stdio 程式請把這部分集中在 `src/api/mcp/stdio.rs`，方便日後替換。T3 尚未開始，等使用者說要開工再認領。

- 2026-12-21 T0（Claude）：使用者同意 commit。已分兩個 commit：`3935246`（程式、`run.bat`、根目錄 `README.md`：SQLite 與環境變數）、`6035ce2`（`docs/handoff`：MCP 文件與記錄）。工作區乾淨。**沒有 push**，repo 沒有任何 remote，使用者尚未提供網址，所以 T0 的「其他人拉得到」還沒達成。使用者表示 Windows 驗證（V1、V2、V3、驗收條件 8）他自己做，結果請他寫回 `spec-mcp.md` 的「驗證進度」，或告訴下一位接手的人。下一步：T3 的前置是 V1；使用者尚未決定要不要先在 Linux 做骨架。

- 2026-12-21 T1（Claude）：完成。使用者回覆第 12 題 stdio、第 16 題 NO（解讀為第一版不需要上傳、下載、新增 bookmark），其餘「照建議」。第 13 題的細節（放進哪一格、要不要還原）留到 T7。使用者**沒有回答** T0 的授權、git remote 網址、Windows 環境，所以 T0 沒做、沒有 commit，V1、V2、V3 仍卡住。下一步：T0 需要使用者給 remote 網址並說明 15 個已修改的檔案怎麼處理；若沒有 Windows，T3 的前置 V1 無法完成，需使用者決定要不要先在 Linux 做骨架（Linux 沒有 `windows_subsystem` 問題，但 V1 的風險會留到最後才發現）。

- 2026-12-21 T2（Claude）：T0 尚未做（沒有 git remote，commit 要等使用者同意），先認領 T2 讀碼可得的部分。已確認：匯出、匯入用 `with_visible(false)` 的頁面 webview 搭配 `evaluate_script_with_callback` 執行腳本並取回結果（`api/host_transfer.rs`），所以「隱藏頁面能執行腳本、用 callback 取結果」在現有程式已有先例，結果寫進 `spec-mcp.md` 的 V2。**沒有實測**：WebKitGTK 沒有 CDP，wry 也沒有截圖 API，Linux 容器驗不出 `screenshot`、`click_at`、`press_key`；V1（`windows_subsystem` 的 stdio）與 V3 只有 Windows 有意義。下一步：等使用者回覆 T1（第 12 到 17 題）與 Windows 環境（第 8 題）；T0 等使用者給 remote 並同意 commit。卡在：T1 的決定、T0 的 commit 授權、Windows 環境。

- 2026-12-21 探索：只新增與更新文件，未改程式。
