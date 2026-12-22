# 規格：架構分工

- 狀態：草稿（Linux 原型已驗證主要做法；Windows 與部分流程尚未驗證）
- 版本：v2
- 更新日期：2026-12-18
- 負責人：

## 技術背景

瀏覽器以 Rust 的 tao、wry 開發（原型使用 wry 0.55.1、tao 0.35）。Linux 走 WebKitGTK，Windows 走 WebView2。

## 建議：介面用前端網頁技術，資料與邏輯在 Rust

| 負責 | 內容 |
|---|---|
| Rust | 視窗（tao）、窗格版面與座標、每個 profile 的隔離資料、profiles 與 bookmarks 的儲存（JSON 或 SQLite）、所有驗證規則 |
| 前端 | 左側 bar、網址列、狀態列、表單、確認對話框的畫面 |
| 溝通 | 前端只送指令（新增、編輯、刪除、切換版面），Rust 驗證並存檔後，把最新狀態推回前端 |

驗證規則只在 Rust 實作一份，前端驗證僅作提示。

## 理由

- 現有 `04-assets/index.html` 原型與 VS Code 配色變數可直接沿用。
- 表單、下拉選單、右鍵選單用 HTML 開發較快。
- 中文輸入法在網頁中支援成熟；純 Rust 繪圖介面需另外實測。

## 原型驗證後的結構（v2 新增）

同一個視窗內由下往上疊三層 webview：

1. **shell**：Vue 主介面，整個視窗大，畫左側 bar、窗格網址列、狀態列。
2. **pages**：每個 profile 一個獨立 webview，各自的 `WebContext` 資料夾（cookie、localStorage 隔離），**不設 ipc handler**。
3. **overlay**：Vue 彈出層（選單、表單、確認、Profiles 清單），整個視窗大、透明，平常隱藏，顯示時蓋在頁面之上。

指令依來源限制（Rust 端檢查）：

| 來源 | 可送的指令 |
|---|---|
| shell | 設定版面、選取窗格、開啟 bookmark、開啟管理視窗（`open_manage`） |
| overlay | 切換管理分頁（`open_manage`）、開啟新增／編輯表單、要求刪除、儲存 bookmark、新增與改名 profile、確認、關閉 |
| 頁面 | 無 |

## 風險與目前狀態

1. **網頁內容與介面分開**：每個 profile 的頁面使用獨立 webview。
   狀態：**Linux 已驗證**。頁面端 `window.ipc` 物件仍會被 wry 注入，但沒有 handler，頁面送出的訊息 Rust 完全收不到。
2. **疊圖問題**：
   狀態：**Linux 已驗證透明 overlay webview 可行**，表單與 Profiles 清單都能蓋在頁面之上並有遮罩，不必退回原生元件或獨立小視窗。**新增 profile 時新 webview 會疊到 overlay 之上，需要把 overlay 拉回最上層（原型的 `raise_overlay`），這一項尚未實測。Windows 的透明與疊放行為尚未驗證。**
3. **Profile 隔離**：
   狀態：**Linux 已驗證**，各 profile cookie 與 localStorage 互相獨立，重啟後保留。Windows 的 WebView2 需另外驗證。
4. **同一視窗多個 webview**：
   狀態：**Linux 已驗證**，同時存在 2 個 profile 頁面加 shell 加 overlay；切換 4 格時有 4 個頁面加 shell 加 overlay。
5. **Linux `gtk::Fixed` 擺放陷阱（新發現）**：不能直接用 wry 的 `set_bounds` 搬移或調整已建立的 webview。
   - wry 在 `gtk::Fixed` 裡只做 `size_allocate`，不更新 Fixed 記住的子元件位置，隱藏中換位置再顯示會跳回舊位置。
   - 隱藏中的 widget 改 `set_size_request`，GTK 不會清掉舊尺寸快取，顯示後仍用舊大小，可能把整個容器撐大、視窗跟著變大。
   - 做法：Linux 一律用 `fixed.move_` 加 `set_size_request` 加 `queue_resize()`，並先顯示再擺放。其他平台維持 `set_bounds`。
6. **視窗縮放**：用上述做法後尚未實測手動縮放。

## 開發順序

1. ~~Rust 原型：一個視窗放 2 個 webview，各自獨立資料夾，驗證登入狀態互不影響。~~ 已完成（Linux）。
2. ~~把 `index.html` 接進來當介面，由 Rust 提供資料。~~ 已完成（原型以 Vue 重寫，沿用配色與版型）。
3. 實作新增、修改、刪除，以及驗證與確認流程。**部分完成**：新增 bookmark 與驗證已驗證；右鍵選單、編輯、刪除確認、新增與刪除 profile、Profiles 改名尚未驗證或尚未實作。
4. 在 Windows（WebView2）重做驗證，重點是疊放順序、overlay 透明、`build_as_child` 的擺放與隱藏後再顯示。

驗證細節與步驟見 `06-review/review-2026-12-18.md`。
