# 驗收清單（Windows x64）

## 0. 免註冊測試（不裝、不改系統）

`tools/tsf-harness` 開一個測試視窗，直接載入 DLL，用真正的 RichEdit、TSF 編輯權限與常駐程序跑 29 項檢查；加 `--pinyin` 改跑漢語拼音的 5 項（先把 `HKCU\Software\jianpin-dev` 的 `Layout` 設為 3，跑完刪除），並量整鍵延遲；`--idle` 量停打 100 秒後的第一個鍵。它不寫登錄檔，也不影響其他 App；只會在 `%LOCALAPPDATA%\jianpin-dev` 留下測試的選字記憶。

1. 建開發版：`cargo build --release -p shanjie-tip -p shanjie-host`。
2. 把 `shanjie_tip.dll`、`shanjie-host.exe` 與 `data` 的 `lexicon`、`packs`、`lm`、`opencc`、`models.tsv` 放到 repo 外的同一個資料夾。
3. 在 `tools/tsf-harness` 執行 `cargo run --release -- <資料夾>`；`--shot <檔.bmp>` 存畫面，`--soak <鍵數>` 改隨機按鍵數。

涵蓋 A01–A05、A08、A10、A12、A14、A15、A20、A22、A24、A29、A30（單一螢幕與縮放）。測不到的是：Windows 如何選用輸入法與分派按鍵、安裝與移除、32 位元 App，以及各家 App 自己的文字欄。

以下幾節要真的安裝才能做。

### 真實按鍵測試（已安裝）

`tools/tsf-harness/apps/run.ps1 -Out <資料夾>` 開一個自己的視窗，用真正的鍵盤事件在 Chromium（WebView2，與 Edge、Chrome 同一套引擎）、WinForms、RichEdit 與 WPF 的文字欄打字，由 Windows 選用輸入法。每個鍵送出前都確認自己在最前面，否則停止；電腦 20 秒沒人使用才開始，結束後還原輸入法。`-Trace` 列出網頁實際收到的標點按鍵，可看出有沒有改鍵工具介入。

`-Modes` 改測中英文狀態：單按 `Shift`、`Ctrl+空白`、由別的程式切換（`WM_IME_CONTROL`）、`Caps Lock`，以及和微軟注音互換之後兩邊都能打注音。它會按兩次 `Caps Lock`，結束時燈和原來一樣。

測不到的是各家 App 自己的編輯器（Word、LINE、Google 文件、VS Code）。

## 1. 安裝

1. 在乾淨的 Windows 11 x64 建立快照。
2. 安裝 `jianpin-<版本>-x64-setup.exe`。未簽章，Windows 會顯示警告。
3. `Win+空白` 切到「簡拼注音」，工作列顯示「注」。
4. 再執行一次安裝程式做修復；用較高版本號的安裝檔做升級。升級後設定與選字記憶都在，不重開機也能馬上打注音與切換中英。
5. 移除。輸入法清單、`Program Files\Jianpin`、`HKCU\Software\Jianpin` 與開機啟動項都沒有殘留；選字記憶依選擇保留或刪除。

### 常駐程序與切換

測試前在工作管理員結束 `shanjie-host.exe`。

| 編號 | 操作 | 預期 |
|---|---|---|
| H01 | 開記事本，切到簡拼注音，等 3 秒再打 `ㄇㄊ` | 出候選 |
| H02 | 在開始功能表搜尋、系統管理員身分的記事本各做一次 | 同上 |
| H03 | 在 Windows 改切換輸入法的按鍵 | 照新的按鍵切換，設定的「狀態」頁跟著變 |
| H04 | 在「狀態」頁選另一個輸入法 | 立即切換，選取跟著移動 |
| H05 | 用 `Win+空白` 切換時看「狀態」頁 | 1 秒內更新 |

`tools/tsf-harness` 的 `host-start-check call installed`、`host-start-check sandbox installed` 分別從一般程序與 AppContainer 要求 Windows 啟動常駐程序。

## 2. 與上游並存

1. 同時安裝上游 BopoMola，兩者都能打字，設定互不影響。
2. 移除其中一個，另一個與微軟注音都正常。兩個方向各做一次。

## 3. 打字（大千，記事本）

| 編號 | 操作 | 預期 |
|---|---|---|
| A01 | `a` `w` 空白 | 送出第一個候選，沒有多餘空格 |
| A02 | `a` `w` `Tab` 空白 | 送出第二個候選 |
| A04 | `a` `8` `'` | 一聲，尚未送出 |
| A08 | `j` `a` `a` `w` | 有四個字的整句，往後捲有「我們」 |
| A09 | 上題選「我們」 | 「我們」留在組字區，其餘繼續 |
| A10 | `a` `w` `Shift+,` | 候選與「，」依序送出 |
| A11 | `a` `w` `Ctrl+,`（微軟注音的標點鍵，改鍵工具也會送） | 候選與「，」依序送出 |
| A12 | 組字中長按空白 | 只送出一次，沒有多餘空格 |
| A15 | `a` `w` `↓` | 展開網格，視窗不跳到另一側 |
| A17 | 點任一候選 | 與按該編號相同 |
| A20 | 單按 `Shift` | 切換中英，組字內容不遺失 |
| A22 | 密碼欄 | 沒有候選窗，不記錄 |
| A24 | 組字中切換 App | 文字最多送出一次，候選窗關閉 |
| A27 | `Win+空白`、`Ctrl+空白` | 由系統處理 |
| A28 | 一個 32 位元 App | 行為相同 |
| A29 | 打字中結束 `shanjie-host.exe` | App 不當掉，之後可恢復輸入 |
| A31 | 開朗讀程式，打 `a` `w` `Tab` | 念出目前的候選字 |
| A30 | 100%、150%、200% 縮放，跨螢幕 | 字清楚，位置正確 |

### 漢語拼音（設定 → 鍵盤排列 → 漢語拼音）

| 編號 | 操作 | 預期 |
|---|---|---|
| P01 | `mingtian` 空白 | 送出「明天」 |
| P02 | `mt` `Tab` 空白 | 送出第二個候選 |
| P03 | `nihao` `,` | 送出「你好，」 |
| P04 | `nihao` `Enter` | 送出 nihao |

### 英文（單按 `Shift` 切到英文）

| 編號 | 操作 | 預期 |
|---|---|---|
| E01 | `tomor` 空白 | 送出 `tomor` 與一個空格，沒有被改字 |
| E02 | `tomor` `Tab` 空白 | 送出 `tomorrow` 與一個空格 |
| E03 | `tomor` `Tab` `2` `.` | 送出 `tomorrow.` |
| E04 | `teh` | 候選有 `the` |
| E05 | 單字打到一半按 `Enter` | 單字送出並換行；舊式 App 可能要再按一次 |
| E06 | 密碼欄、終端機 | 沒有候選窗，直接輸入 |
| E07 | 工作列選單關閉「英文候選字」 | 英文直接輸入 |

## 4. App

記事本、執行對話框、Chrome、Edge、Firefox、Google 文件、Word、Excel（直接在儲存格開始打）、LINE、Discord、VS Code、Windows Terminal、開始功能表搜尋、系統管理員身分執行的 App、全螢幕遊戲。每個看三件事：第一個鍵有沒有掉、候選窗位置、Enter 會不會誤送。

## 5. 效能

1. 用帶 `timing` 的建置（`build-msi.ps1 binaries -Timing`）打 5 分鐘測試文字。計時檔會透露打字節奏，量完刪除。
2. 安裝檔的 `shanjie-host.exe` 用 `-Pgo` 建置。事件 3（整鍵）P95 不超過 16 ms，最慢不超過 50 ms；另記錄事件 60（管線往返）與 66（候選窗更新）。

## 6. 試用

連續 7 天當主要輸入法，記錄每次選錯、卡住與被迫切換的情況。
