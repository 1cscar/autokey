# autokey 的 macOS 版

這份寫 autokey 和上游（BopoMola）macOS 版不同的地方。和 `macos-shell.md`、`install-and-update.md` 牴觸時以這份為準。打字規則見 `mobile-scheme.md`。

## 1. 身分

| | 正式版 | 開發版 |
|---|---|---|
| bundle ID | `io.github.1cscar.inputmethod.autokey` | 後面加 `.dev`（`build-app.sh` 的預設） |
| 檔名 | `autokey.app` | `autokey-dev.app` |

- 設定程式是 `Contents/Helpers/autokey 設定.app`，啟用小指令是 `Contents/Helpers/autokey`。
- 選字記憶、設定與自訂詞都在 autokey 自己的 container。不讀、不搬、不刪上游的檔案，兩個輸入法可以同時安裝；bundle 不放 `container-migration.plist`。
- Swift 目標、C 函式與 `SHANJIE_*` 變數沿用上游的名稱，使用者看不到。模型檔從上游的 Release 下載。
- `IdentityTests` 與 `scripts/check-app.sh` 擋下上游的 ID、Team、更新來源與網站，也擋下任何家目錄路徑（打包時用 `strip -S` 去掉除錯資訊）。

## 2. 沒有自動更新

- 沒有 Sparkle、更新程式與通知；entitlements 沒有 `network.client`，輸入法不連網。
- 「關於」頁只有一個在瀏覽器開啟 GitHub Release 的連結。
- Mac 的標籤是 `mac-X.Y.Z`，Windows 是 `win-X.Y.Z`；不用 `v` 開頭（會觸發上游的發版流程）。

## 3. 按鍵

程式在 `macos/Sources/ShanjieKit/Mobile.swift`。

- 「輸入方式」有手機式（按鍵習慣 3，預設）與完整注音（習慣 0）。每次建立引擎都先送習慣，再送即時預測與可省略韻母；手機式固定開著這兩項，使用者存的值不動。雙拼不使用手機式。
- 切換輸入方式時，組字區的文字先送出。
- 空白送出組字後，長按產生的重複空白吞掉，直到下一次按下。
- 含 `Control` 的鍵交給 App；開著「用 Ctrl 打全形標點」時那 11 組標點鍵除外。`Command` 一律交給 App。
- `Caps Lock`：組字中照樣打注音；沒有組字時照 macOS 的行為，不攔截。
- 空白不等背景的語意重排：送出的一定是畫面上的第一項。
- 單按 `Shift` 切換中英，預設開。切到英文時先送出已完成的字，未完成的注音丟掉；切回中文時送出打的英文。
- 英文單字（`mobile-scheme.md` §11）：密碼欄、終端機（`LeftContext.terminals`）、取不到識別碼的 App 與關掉「英文候選字」時不組字。單字開著時按 `Command`、`Control`、`Option` 組合鍵，先送出單字，再把按鍵交給 App。
- 速度優先預設開。

## 4. 候選窗

- macOS 26 起用 Liquid Glass，之前用系統的毛玻璃；字型是系統字，反白是系統強調色。
- S1：第 0 項淡色膠囊加一條強調色短條，`⇥` 標在第 1 項。S2、S3：反白項是強調色膠囊並顯示編號。系統開著「增加對比」時，預選的膠囊加外框。
- 單項文字最寬 240 pt；整列超過螢幕寬度減 24 pt 時，從最長的項目開始以「…」截短（`CandidateFit`）。
- 直排每項附讀音。
- 旁白（VoiceOver）開著時念出反白項，沒有反白時念第 0 項；關著時不送出任何文字。

## 5. 設定

SwiftUI 的側邊欄視窗，分頁依序是狀態、一般、選字、外觀、選字記憶、關於；改了就存。診斷在「狀態」頁。手機式用不到的選項只在完整注音時顯示。

## 6. 自訂詞

`Application Support/autokey-words/user-words.tsv`（在 container 裡），格式見 `mobile-scheme.md` §9。設定的「編輯…」會建立檔案並用「文字編輯」開啟。連結、別人擁有的檔案、超過 64 KiB 與非 UTF-8 的內容視為沒有自訂詞。

## 7. 已知問題

- 用安裝程式重新安裝後，選單列的輸入法選單可能不列 autokey，圖示也不更新；系統的啟用清單仍有它，安裝程式的「切換到 autokey」切得過去，重新開機後恢復。原因未確定。
- 同一個 bundle ID 有兩份 `.app`（例如 `build/` 裡還留著一份）時，系統可能啟動不是安裝的那一份。實機測試前先執行 `make clean-bundle`。
- 只有 arm64；沒有 Developer ID。

## 8. 驗證

`MobileShellTests`、`IdentityTests`、`CandidateCellTests`；其餘照 `CONTRIBUTING.md`。
