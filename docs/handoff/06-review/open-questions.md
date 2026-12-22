# 待確認問題

- 狀態：草稿
- 版本：v5
- 更新日期：2026-12-21
- 負責人：

## 未解決

2. 需求中提到的「上面」是指每個窗格頂端的細網址列，還是整個視窗最上方另有一條 bar？
4. Profile 是否可以同名？（建議不行）
5. 同一個 profile 下 bookmark 是否可以同名？（建議不行）
6. 切換版面時，縮小版面被拿掉的窗格裡的 bookmark 目前一律退到背景；再放大回來時新窗格是空的，不會記住上次的組合。要不要記住？重啟後窗格內容目前也不存檔，要不要存？
7. 版面切換 1／2／4 的介面：建議狀態列改用版面圖示加快捷鍵（`Ctrl+Alt+1／2／4`），待確認。
8. （v2 新增）是否有 Windows 環境可以驗證？原型只在 Linux（WebKitGTK）驗證，你的目標平台是 WebView2，疊放順序、overlay 透明、webview 隱藏後再顯示的行為都需要在 Windows 重做一次，見 `03-specs/spec-architecture.md` 的開發順序第 4 項。

9. （新增）F11 全螢幕時，左側 bar 與狀態列要維持顯示（目前做法），還是隱藏以留給頁面？要不要支援 Esc 離開全螢幕？

10. （2026-12-20 新增）已開啟的 bookmark 被「跳過去」時不會重新載入，所以目前沒有一鍵回到 bookmark 首頁的方法，只能重新輸入網址。是否需要（例如在已顯示的 bookmark 上再點一次、或網址列旁的首頁按鈕）？
11. （2026-12-20 新增）刪除 bookmark 時，若它的頁面正在窗格裡，窗格會變空；要不要改成自動補上背景的其他頁面？

## 待辦（不需要使用者決定，但尚未完成）

- 驗證同一個 profile 的兩個 bookmark 在 wry 下真的共用 cookie 與登入（程式端是共用同一個 `WebContext`，尚未實測）；Windows（WebView2）同一資料夾開多個 webview 的行為也要驗證。
- 驗證改 bookmark 的所屬 profile 後，頁面重建的視覺行為（短暫空白）。
- 驗證新增 profile 時，新 webview 疊到 overlay 之上，`raise_overlay` 能否把 overlay 拉回最上層。
- 驗證管理視窗的編輯 bookmark、刪除 bookmark 與 profile 的確認流程（Linux 與 Windows 實機）。
- 驗證手動縮放視窗後各窗格位置與大小，特別是「把視窗縮小」是否縮得動（見 `review-2026-12-18.md`）。
- 確認按一次鍵收到兩次「按下」的來源（測試工具或 tao），並用真實鍵盤驗證。
- 清掉原型的除錯程式，見 `review-2026-12-18.md` 最後一節。
- `04-assets/index.html` 仍是舊版原型（左側 bar 列 profile），尚未改成 bookmark。

## 已解決

- MCP 第 12 到 17 題（2026-12-21，T1）：連線走 stdio 由 client 啟動；背景頁面截圖與座標點擊自動放進窗格（先看 V2）；開新分頁在原頁面開啟；臨時網址放第二版；第一版不需要上傳、下載、新增 bookmark；「選擇視窗」指窗格與背景頁面，不提供獨立選 profile 的工具。細節與「Claude 解讀」的部分見 `DECISIONS.md` 2026-12-21「確認 MCP 第 12 到 17 題」。

- 點 bookmark 時所屬 profile 不在畫面上怎麼辦（原第 1 題）、profile 少於窗格數怎麼辦（原第 3 題）：2026-12-20 重新定義，窗格顯示 bookmark，與 profile 無關；bookmark 不在窗格就放進選取的窗格，已在窗格就跳過去，同一個 bookmark 只有一份頁面。見 `DECISIONS.md`。
- 彈出的表單與選單如何避免被頁面 webview 蓋住（原第 8 題）：在 Linux 原型驗證，用整個視窗大小的透明 overlay webview 可行，表單與 Profiles 清單都能蓋在頁面之上。限制：新增 profile 的情況與 Windows 尚未驗證。見 `03-specs/spec-architecture.md` 與 `DECISIONS.md`。
