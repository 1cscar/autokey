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

## 本機略過的一項測試

`build` 在 CI 以外略過 `shanjie-host` 的 `layout_hot_swap_invariants_and_pending_setter_retention`。

- 失敗的檢查：`pipe GetConfig matches atomic swapped ClientConfig`，只差 `app_chat_state` 一欄。
- 原因：測試拿連線取得的設定和全域設定比。主程式只對一般權限（Medium、未提升）的用戶端查出它是哪個程式，查到就填「一般」（1）；全域設定永遠是「不顯示」（0）。所以在一般桌面上執行必定不同。
- CI 會過：GitHub 的 Windows 執行環境以系統管理員執行且關閉 UAC，用戶端不符合條件，兩邊都是 0。
- 是測試的問題，不是輸入法的：把同一個測試檔改成主程式排除的檔名（`APP_CHAT_BLOCKED_EXES`）在本機執行，就會通過。

## 簽更新清單

公開之後才簽。金鑰只在 Mac 的鑰匙圈，不匯出、不複製。

```bash
curl -fLO https://github.com/1cscar/autokey/releases/download/win-X.Y.Z/autokey-X.Y.Z-x64-setup.exe
shasum -a 256 autokey-X.Y.Z-x64-setup.exe   # 和 publish 印出的相同才繼續
scripts/windows/make-update-feed.sh autokey-X.Y.Z-x64-setup.exe windows/updates.txt
```

只提交 `windows/updates.txt` 並推到 `autokey`。推上去就生效；在裝好新版的電腦按「關於 → 立即檢查更新」，要顯示已是最新版本。

## CI

`.github/workflows/windows.yml` 在乾淨的電腦上跑同一個 `build`，只在動到 Windows 版用到的檔案時執行。它不擋發佈，失敗再處理。上游的完整 CI（Linux、macOS、ARM64）是 `ci.yml` 與 `linux-packages.yml`，只能手動執行；要發佈那些版本前先跑一次。
