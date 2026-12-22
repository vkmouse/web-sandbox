# 原型：多 profile 瀏覽器（Rust + Vue）

- 狀態：草稿（概念驗證，不是正式版）
- 版本：v1
- 更新日期：2026-12-18
- 負責人：

由 `rust-vue-example.zip` 框架改寫。框架本身的說明保留在 `readme-framework.md`（內容是 Windows 的建置方式，與本原型的 Linux 驗證流程不同）。

驗證目的、結果與已知問題見 `../06-review/review-2026-12-18.md`，架構見 `../03-specs/spec-architecture.md`。

## 這份是快照

這個資料夾是 2026-12-18 從 `/workspaces/mcp-devbox/workspace/multi-profile-poc/`（遠端）複製的原始碼，**不含** `target/`、`node_modules/`、`dist/`（重新建置就會產生）。之後若兩邊各自修改會分岔，請以其中一份為準並同步。

## 內容

```
07-prototype/
├── readme-framework.md          原框架的說明（Windows 建置）
├── rust-vue-example-app/        Rust：wry 0.55.1 + tao 0.35
│   └── src/
│       ├── main.rs              事件迴圈、F11 全螢幕
│       ├── api/host.rs          視窗內所有 webview 的擁有者、版面、彈出層
│       ├── api/ipc.rs           指令定義與「哪個來源能送哪些指令」
│       ├── service/layout.rs    1／2／4 格的座標計算
│       ├── service/store.rs     profiles 與 bookmarks 的儲存與驗證
│       └── infra/fixture.rs     測試用本機頁面伺服器與除錯通道（真正的瀏覽器不需要）
└── rust-vue-example-ui/         Vue 3 + TypeScript（Vite）
    └── src/views/               ShellView（主介面）、OverlayView（彈出層）
```

## 建置與執行（Linux，已驗證）

需要 Rust（cargo）、Node.js、WebKitGTK 4.1 開發套件。

```
cd rust-vue-example-ui && npm install && npm run build
cd ../rust-vue-example-app && cargo build
RUST_VUE_EXAMPLE_DATA_DIR=/tmp/poc-data ./target/debug/rust-vue-example-app
```

- `RUST_VUE_EXAMPLE_DATA_DIR` 必須設定（存放 `state.json` 與各 profile 的瀏覽資料），沒設會直接結束。
- 前端 `dist/` 在編譯期嵌進執行檔，改前端後要重新 `cargo build`。
- Windows（WebView2）**尚未驗證**。

## 快捷鍵

| 按鍵 | 功能 |
|---|---|
| F11 | 切換視窗全螢幕（左側 bar 與狀態列維持顯示）。300ms 內的第二次按下會被忽略（防彈跳） |

## 除錯用環境變數

設定 `POC_DEBUG=1` 後：

- 啟動 6 秒後自動印出各 webview 的狀態與 GTK 實際位置。
- 開啟 `http://127.0.0.1:17800/__cmd?json=<指令 JSON>`（加 `&src=overlay` 模擬彈出層來源），可從終端機觸發指令，例如 `{"cmd":"set_layout","count":4}`。
- 開啟 `http://127.0.0.1:17800/__dump` 立即印出狀態。

測試頁面（`http://127.0.0.1:17800/?who=<名稱>&page=<頁名>`）會顯示該 profile 的 cookie、localStorage 是否為自己的，以及 `window.ipc` 的狀態。

## 已知限制與遺留

見 `../06-review/review-2026-12-18.md`。重點：

- 新增 profile、右鍵選單、編輯與刪除確認、視窗手動縮放尚未驗證。
- Profiles 清單尚無改名。
- `host.rs` 的 `on_resize()` 與 `toggle_fullscreen()` 的 `eprintln!` 不受 `POC_DEBUG` 控制，收尾時要清掉或限定。
- `.gitignore` 沿用框架的白名單，列出的 `build.bat`、`run.bat` 等檔案在本原型不存在，無影響。
