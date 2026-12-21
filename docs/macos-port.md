# macOS 版規劃

進行中，在分支 `mac`。現在的行為見 [`spec/macos-autokey.md`](spec/macos-autokey.md)。

已在一台 Mac 實測（TextEdit、Safari、Chrome、LINE、VS Code、密碼欄、Spotlight，以及換版後保留選字記憶與設定）。沒有 Developer ID，安裝檔是 ad-hoc 簽章。

## 1. Windows 開發時守住的規則

- 打字規則只寫在核心；外殼只送按鍵、畫畫面。Windows 專用的判斷留在 `windows/`。
- 新增給外殼用的功能時，同時加進 `shanjie.h`，不要只讓 Windows 直接呼叫 Rust。
- `windows/proto` 是 Windows 兩個程序之間的格式，不是跨平台介面。
- 用到 CPU 或作業系統功能的程式要有一般版本；改核心後跑一次 `cargo check -p core --target aarch64-apple-darwin`。
