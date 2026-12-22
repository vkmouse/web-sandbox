# 交付資料夾說明

> 接手 MCP 開發：先讀 `06-review/progress-mcp.md`。

本資料夾是專案交付的單一事實來源。接手的人只需閱讀本檔，就能知道每個資料夾放什麼、如何命名、如何更新。

## 資料夾結構

```
handoff/
├── README.md          # 本檔：結構定義與使用規則
├── CHANGELOG.md       # 變更記錄（依時間由新到舊）
├── DECISIONS.md       # 重要決策記錄與原因
├── 01-overview/       # 專案概述
├── 02-requirements/   # 需求
├── 03-specs/          # 規格
├── 04-assets/         # 資源檔
├── 05-references/     # 參考資料
├── 06-review/         # 審查與驗收
└── 07-prototype/      # 原型原始碼（Rust + Vue，不含編譯產物）
```

## 各資料夾用途

| 資料夾 | 放什麼 | 典型檔案 |
|---|---|---|
| `01-overview/` | 專案目標、範圍、名詞表、聯絡人 | `overview.md`, `glossary.md`, `contacts.md` |
| `02-requirements/` | 需求描述、優先順序、驗收條件 | `requirements.md`, `acceptance-criteria.md` |
| `03-specs/` | 開發需要照做的詳細規格，一個主題一個檔案 | `spec-<主題>.md` |
| `04-assets/` | 交付時會用到的素材與資料檔 | 圖片、字體、資料檔、設定檔 |
| `05-references/` | 背景資料、範例、競品或外部文件連結 | `links.md`, 截圖, PDF |
| `06-review/` | 審查意見、待辦問題、驗收結果 | `open-questions.md`, `review-<日期>.md` |
| `07-prototype/` | 概念驗證用的原型原始碼與執行說明，不含 `target/`、`node_modules/`、`dist/` | `README.md`, 原始碼 |

## 命名規則

- 資料夾與檔名一律使用小寫英文、數字、連字號（`-`），不使用空白與中文檔名。
- 有順序的資料夾以兩位數字開頭（`01-`、`02-`）。
- 規格檔以 `spec-` 開頭，審查檔以 `review-` 加日期（`review-2026-12-18.md`）。
- 日期格式一律為 `YYYY-MM-DD`。
- 內容以 Markdown（`.md`）撰寫；資料檔優先使用 JSON 或 CSV。

## 文件標頭

每個 `.md` 檔案開頭建議包含：

```
# 標題
- 狀態：草稿 / 審查中 / 已定案
- 版本：v1
- 更新日期：YYYY-MM-DD
- 負責人：
```

## 更新規則

1. 修改任何檔案後，在 `CHANGELOG.md` 新增一筆記錄（日期、變更內容、影響範圍）。
2. 做出會影響他人的重要決定時，在 `DECISIONS.md` 記錄決定、原因與替代方案。
3. 已定案的檔案要修改時，先更新版本號，不直接覆蓋舊內容的意義。
4. 未解決的問題寫進 `06-review/open-questions.md`，解決後移到該檔的「已解決」區。

## CHANGELOG 格式

```
## YYYY-MM-DD
- [新增|修改|刪除] 檔案路徑：一句話說明
```

## DECISIONS 格式

```
## YYYY-MM-DD 決策標題
- 決定：
- 原因：
- 替代方案：
- 影響範圍：
```

## 交付前檢查清單

- [ ] 各資料夾都有內容，或在本檔標明「不適用」
- [ ] 所有檔案符合命名規則
- [ ] `CHANGELOG.md` 與 `DECISIONS.md` 已更新
- [ ] `06-review/open-questions.md` 中沒有阻擋交付的未解決問題
- [ ] 檔案狀態皆已標示（草稿／審查中／已定案）
