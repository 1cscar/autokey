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

## 2. 自動更新

只有一個程式會連網：`Contents/Helpers/autokey 更新.app`（ID 是輸入法的 ID 加 `.updater`），不在沙盒、沒有 entitlements，內嵌 Sparkle（版本釘在 `macos/Package.resolved`，去掉給沙盒程式用的 XPC 服務）。輸入法與設定程式沒有 `network.client`，不連結 Sparkle，也沒有連網的程式碼（`IdentityTests`、`scripts/check-app.sh`）。

**什麼時候檢查**
- 「自動檢查更新」預設開，在「關於」頁可關。開著時每天最多一次：輸入法啟動 60 秒後看一次，之後每小時看是否到期；時鐘被往回調時視為到期。設定存在輸入法自己的偏好裡（`updateAutoCheck`、`updateLastCheck`）。
- 到期時輸入法只開啟更新程式，不經手結果。更新程式先安靜地查；沒有新版或查不到時不顯示任何東西就結束。
- 有新版時，等鍵盤滑鼠停下 8 秒才顯示視窗；等了一小時還等不到就結束，隔天再查。視窗浮在其他程式上面，直到使用者回應：開著「幕前調度」時，一般視窗會在切換程式後縮到螢幕邊緣。
- 「立即檢查」不受開關與一天一次的限制，不論結果都會顯示。輸入法用「帶著文件開啟」告訴更新程式這是使用者按的：沙盒程式帶的啟動參數會被系統丟掉。
- 使用者按下安裝才會更新；不會自己裝。「跳過這個版本」有效。

**信任什麼**
- 輸入法的 Info.plist 有 `SUFeedURL`（主分支的 `macos/updates.xml`）與 `SUPublicEDKey`（`macos/update-key.pub`）。更新程式只讀包著它的那一份輸入法，而且那一份必須裝在 `Input Methods` 資料夾。
- 清單與下載檔都要有對應的 EdDSA 簽章，下載檔在解壓縮前就驗。不收安裝套件（`.pkg`），不接受換金鑰。App 是 ad-hoc 簽章，沒有開發者身分可以比對，所以能不能更新只看這把金鑰：**私鑰遺失就無法再發更新，外洩則別人可以發假的更新**。私鑰只在發版者的鑰匙圈（帳號 `autokey`）。
- 送出去的只有對 GitHub 的下載要求；`SUEnableSystemProfiling` 是 false，不送電腦資料。

**哪些組建會更新**
- 只有 `AUTOKEY_UPDATES=1` 且是正式 ID 的組建有上面的設定；其他組建不檢查，「關於」頁會說明。
- `AUTOKEY_UPDATE_TEST_FEED`、`AUTOKEY_UPDATE_TEST_KEY` 供本機演練，只收開發版 ID、`http://127.0.0.1` 與另一把金鑰。

**發版**
1. 寫 `docs/releases/mac-X.Y.Z.txt`（純文字，更新視窗會顯示），提交。
2. `scripts/package-release.sh X.Y.Z` 產生 `build/release/`：安裝程式、給更新用的 zip（和安裝程式裡的那一份逐位元相同）、SHA-256 與簽好的 `updates.xml`。
3. 裝這一份來測。通過後才建標籤與 Release，附上前三個檔案。Mac 的標籤是 `mac-X.Y.Z`，Release 加 `--latest=false`；Windows 是 `win-X.Y.Z`；不用 `v` 開頭（會觸發上游的發版流程）。
4. 最後把 `updates.xml` 放到 `macos/updates.xml` 推到主分支。這一步之後使用者才看得到新版，所以下載檔必須已經公開。推其他程式碼不會觸發更新。

## 3. 按鍵

程式在 `macos/Sources/ShanjieKit/Mobile.swift`。

- 「輸入方式」有手機式（按鍵習慣 3，預設）與完整注音（習慣 0）。每次建立引擎都先送習慣，再送即時預測與可省略韻母；手機式固定開著這兩項，使用者存的值不動。雙拼不使用手機式。
- 切換輸入方式時，組字區的文字先送出。
- 空白送出組字後，長按產生的重複空白吞掉，直到下一次按下。
- 含 `Control` 的鍵交給 App；開著「用 Ctrl 打全形標點」時那 11 組標點鍵除外。`Command` 一律交給 App。
- `Caps Lock`（手機式且「單按 `Shift` 切換中英」開著時）：燈亮是 autokey 自己的英文，燈滅回中文；切換時先送出組字區，並顯示「英」「中」。亮著時字母是小寫，`Shift` 才是大寫；不出單字的地方（終端機、關掉「英文候選字」）由殼直接送出小寫字母。密碼欄照鍵盤原樣。
  - 要使用者先關掉系統的「使用大寫鎖定鍵來切換『ABC』及目前輸入方式」（鍵盤 → 輸入方式 → 編輯 → 所有輸入方式）。它開著時，macOS 在按鍵到達輸入法之前就換成 ABC，輸入法攔不到也不能替使用者關；設定視窗寫明步驟並可開啟鍵盤設定。
  - 2026-12-23 在 macOS 27 實測（ABC、蘋果注音與 autokey 都啟用）：`TICapsLockLanguageSwitchCapable` 是 false 時照樣換到 ABC，新開的 App 也一樣；關掉系統開關後由 autokey 切換。所以維持 true，讓那個開關一定列在系統設定裡。
  - 其他輸入方式照 macOS 的行為。
- 密碼欄：macOS 在標準密碼欄只允許英文鍵盤，輸入法不會收到按鍵。英文單字不組字，選字記憶暫停。殼不因安全輸入停掉中文：它是整台電腦共用的狀態，別的程式（例如終端機的「安全鍵盤輸入」）開著時也會是真。
- 空白不等背景的語意重排：送出的一定是畫面上的第一項。
- 單按 `Shift` 切換中英，預設開。切到英文時先送出已完成的字，未完成的注音丟掉；切回中文時送出打的英文。
- 英文單字（`mobile-scheme.md` §11）：密碼欄、終端機（`LeftContext.terminals`）、取不到識別碼的 App 與關掉「英文候選字」時不組字。單字開著時按 `Command`、`Control`、`Option` 組合鍵，先送出單字，再把按鍵交給 App。
- 速度優先預設開。

## 4. 候選窗

- macOS 26 起用 Liquid Glass，之前用系統的毛玻璃；字型是系統字，反白是系統強調色。
- S1：第 0 項淡色膠囊加一條強調色短條，`⇥` 標在第 1 項。S2、S3：反白項是強調色膠囊並顯示編號。系統開著「增加對比」時，預選的膠囊加外框。
- 單項文字最寬 240 pt；整列超過螢幕寬度減 24 pt 時，從最長的項目開始以「…」截短（`CandidateFit`）。
- 橫排開啟捲動（`shanjie_engine_set_mobile_scroll`，`mobile-scheme.md` §4）：反白右邊留 2 項，格子滑到新位置；系統開著「減少動態效果」時直接換。後面還有時最右一格往右淡出，前面還有時最左一格往左淡出；開著「增加對比」時不淡出。
- 有更多候選時列尾的 `⌄` 可以點，等同 `↓`。滾輪或觸控板在清單上捲動，一格（觸控板 40 pt）換一頁；S1 也可以。滑動後的慣性不算。
- 選字中預覽會改變組字區的長度，候選窗停在打開時的位置，不跟著移動。
- App 沒給過行位置時，放在主螢幕可見範圍的底部中央。
- 直排每項附讀音。
- 旁白（VoiceOver）開著時念出反白項，沒有反白時念第 0 項；關著時不送出任何文字。

## 5. 設定

SwiftUI 的側邊欄視窗，分頁依序是狀態、一般、選字、外觀、選字記憶、關於；改了就存。診斷在「狀態」頁。手機式用不到的選項只在完整注音時顯示。

## 6. 自訂詞

`Application Support/autokey-words/user-words.tsv`（在 container 裡），格式見 `mobile-scheme.md` §9。設定的「編輯…」會建立檔案並用「文字編輯」開啟。連結、別人擁有的檔案、超過 64 KiB 與非 UTF-8 的內容視為沒有自訂詞。

## 7. 已知問題

- 輸入法的檔案只要消失過一瞬間，系統就會把它從選單列的輸入法選單拿掉，而且不會自己加回來：重新開機，或在系統設定移除再加入才會恢復（啟用清單裡仍有它；重新啟動 `TextInputMenuAgent`、補發變更通知都沒有用）。所以換版本時新舊兩份一次對調（`renamex_np` 的 `RENAME_SWAP`）：`install-ime.sh` 用新版啟用小指令的 `--swap`，自動更新由 Sparkle 對調。2026-12-22 在 macOS 27 實測：舊的兩步換檔重裝後會消失，對調後三次重裝都還在。
- 裝給所有帳號的那一種（`/Library/Input Methods`，`RootStage.swift`）仍是兩步換檔，重裝後可能要重新開機。
- 同一個 bundle ID 有兩份 `.app`（例如 `build/` 裡還留著一份）時，系統可能啟動不是安裝的那一份。實機測試前先執行 `make clean-bundle`。
- 只有 arm64；沒有 Developer ID。

## 8. 驗證

`MobileShellTests`、`IdentityTests`、`CandidateCellTests`、`UpdatesTests`、`UpdateHostTests`；其餘照 `CONTRIBUTING.md`。
