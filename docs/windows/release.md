# 發佈 Windows 版

全部用 `scripts/windows/release.ps1`（PowerShell 7）。每一步只收上一步通過的同一批檔案，所以公開的一定是測過的那一個。

需要：`CONTRIBUTING.md` 的建置環境、`WIX` 指到 WiX Toolset 3.14、`scripts/fetch-models.sh` 下載過模型。

| 步驟 | 指令 | 要人做的事 |
|---|---|---|
| 1. 建置與自動測試 | `release.ps1 build -Version X.Y.Z` | 無 |
| 2. 升級實測 | `release.ps1 test -Version X.Y.Z` | 在安裝視窗按更新、允許權限、關閉視窗，之後不動鍵盤滑鼠 |
| 3. 重新開機後 | `release.ps1 restart -Version X.Y.Z` | 先重新開機 |
| 4. 公開 | `release.ps1 publish -Version X.Y.Z -Confirmed` | 先同意 |
| 5. 簽更新清單 | 在存有金鑰的 Mac 上，見下 | 允許使用鑰匙圈 |

- 先提交、再執行第 1 步；第 4 步前把提交推到 `autokey` 分支。修正都在本機測完再推一次，不要一個修正推一次。
- 更新說明寫在 `docs/releases/win-X.Y.Z.md`。標籤是 `win-X.Y.Z`，不用 `v` 開頭，打在建置安裝檔的那個提交上。
- 改動沒有碰到 `windows/tip`、`windows/host`、`windows/installer*`、`windows/setup*` 或 `data` 時，可以用 `-SkipRestart` 省掉第 3 步。
- `publish` 不加 `-Confirmed` 只檢查、不公開。

## 每次都測什麼，為什麼

| 項目 | 出過的問題 |
|---|---|
| 升級前就開著、沒有重開的程式 | 更新後沒有候選窗，單按 `Shift` 也切不了（0.3.3 公開前） |
| 按完權限視窗後第一個新開的瀏覽器 | 被隱藏的微軟拼音接手（0.3.0） |
| 重新開機後的模型檔與刪除登記 | 重新開機後模型檔被刪，不能打字（0.2.1） |
| 選字記憶逐筆、設定逐項比對 | — |
| 程式與提交裡的使用者名稱、本機路徑、金鑰 | 安裝檔夾帶本機路徑（0.3.1） |

改了 `windows/proto` 的格式或欄位的意思，要提高 `PROTO`（`docs/spec/windows-tip.md` §6.16）。

## 結果有三種

| 結果 | 意思 | 接下來 |
|---|---|---|
| 通過（結束代碼 0） | 每一項都做完，而且都對 | 下一步 |
| 失敗（1） | 輸入法或測試本身有錯 | 查原因；重跑通過不算解決 |
| 中斷（3，`INTERRUPTED`） | 電腦不適合測試，所以沒有結果：別的程式到了前景、有人用了鍵盤、螢幕鎖定、處理器太忙 | 照畫面說的處理，再執行同一個指令 |

- 中斷不算通過，也不會自動重跑。`test` 在安裝已經通過之後才中斷時，加 `-Resume` 只做剩下的打字測試，不必重新安裝。
- 每次的每一項結果都留在 `build/release/results.tsv`，要統計哪一項常失敗就看它。
- 找不到候選窗時，紀錄會分開「候選窗在，是測試沒看到」「候選窗存在但沒有顯示」「沒有建立候選窗」，並記下前景程式、主程式與佈景主題的狀態，不記輸入內容。
- 對比佈景主題另外用 `tools/tsf-harness/apps/contrast.ps1` 重複測，每次都算數。
- 字還沒打完時焦點離開輸入框，就算馬上回來，瀏覽器也已經自己結束組字，候選窗收起是對的。剛切換對比佈景主題時，瀏覽器元件偶爾會這樣移動焦點，那一次算中斷。`apps-harness.exe --focus-blink` 刻意移動焦點，檢查組字結束時沒有候選窗、字沒有掉、下一個按鍵正常。

## 簽更新清單

公開之後才簽。金鑰只在 Mac 的鑰匙圈，不匯出、不複製。

```bash
curl -fLO https://github.com/1cscar/autokey/releases/download/win-X.Y.Z/autokey-X.Y.Z-x64-setup.exe
shasum -a 256 autokey-X.Y.Z-x64-setup.exe   # 和 publish 印出的相同才繼續
scripts/windows/make-update-feed.sh autokey-X.Y.Z-x64-setup.exe windows/updates.txt
```

只提交 `windows/updates.txt` 並推到 `autokey`。推上去就生效；在裝好新版的電腦按「關於 → 立即檢查更新」，要顯示已是最新版本。

## CI

`.github/workflows/windows.yml` 在乾淨的電腦上跑同一個 `build`，只在動到 Windows 版用到的檔案時執行。只改 `windows/updates.txt` 不會執行，它不進任何程式或測試。它不擋發佈，失敗再處理。上游的完整 CI（Linux、macOS、ARM64）是 `ci.yml` 與 `linux-packages.yml`，只能手動執行；要發佈那些版本前先跑一次。
