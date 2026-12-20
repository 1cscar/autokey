# macOS 版規劃

還沒動工。這份記錄哪些已經能共用、要接哪些線、Windows 開發時要守住什麼，讓之後不必重寫。

## 1. 現況

- 核心（`core/`）不含 Windows 專用的行為；`cargo check -p core --target aarch64-apple-darwin` 通過。這只檢查型別，沒有在 Mac 上執行過。
- 上游的 macOS 外殼（`macos/`，Swift、InputMethodKit）完整保留，但還不認得按鍵習慣 3。行為見 `docs/spec/macos-shell.md`。

## 2. 已能共用

| 部分 | 位置 |
|---|---|
| 手機式按鍵、整句、網格、英文候選、漢語拼音 | `core/src/engine/mobile_scheme.rs`、`pinyin_mode.rs`、`english_typing.rs` |
| 選字記憶與自訂詞 | 核心的 learner 與 `shanjie_engine_set_user_words` |
| C 介面 | `core/include/shanjie.h`：`set_key_scheme(3)`、`mobile_state`、`mobile_reading` |
| 規格與驗收按鍵 | `docs/spec/mobile-scheme.md`、`docs/acceptance.md` §3 |
| 效能訓練程式 | `core/examples/pgo_train.rs`，Mac 上可以照樣產生 profile |

## 3. 要做的事

1. **身分**：換掉 bundle ID、顯示名稱、圖示與設定位置，和上游的「善解」並存；`scripts/build-app.sh` 與 `macos/` 的測試裡寫死的值一起改。更新（Sparkle）保持關閉。
2. **按鍵**：`KeyMap.swift` 送 `Tab`、`↓`、一聲鍵 `'`；切到英文後的字母帶 `MOD_ENGLISH`（32）；長按空白只送一次。
3. **設定**：`CoreEngine` 加 `setKeyScheme`，建立與切換詞包後都要呼叫；設定視窗加鍵盤排列、空白鍵與英文候選字。
4. **候選窗**：單列與 5×9 網格已有現成的玻璃候選窗；補預選樣式、`Tab` 提示、左緣鎖定與直排注音欄，尺寸見 `docs/spec/mobile-scheme.md` §8。
5. **中英切換**：沿用上游的單按 Shift；切換輸入法一律交給系統。
6. **驗收**：`swift test`、記事本、Safari、Chrome、Word、LINE，以及密碼欄。
7. **公開**：Developer ID 簽章與公證。

需要一台 Mac（Xcode 16 以上）才能建置和實測。

## 4. Windows 開發時守住的規則

- 打字規則只寫在核心；外殼只送按鍵、畫畫面。Windows 專用的判斷留在 `windows/`。
- 新增給外殼用的功能時，同時加進 `shanjie.h`，不要只讓 Windows 直接呼叫 Rust。
- `windows/proto` 是 Windows 兩個程序之間的格式，不是跨平台介面。
- 用到 CPU 或作業系統功能的程式要有一般版本；改核心後跑一次第 1 節的檢查。
