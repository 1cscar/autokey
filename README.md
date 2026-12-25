<p align="center"><b>繁體中文</b> · <a href="README.en.md">English</a></p>

# autokey

手機式的注音輸入法，有 Windows 版與 Mac 版。每個字只打第一個注音，例如打 `ㄇㄊ` 就有「明天」；英文也有候選字。選字全部在你的電腦上完成，輸入內容不連網。

| | 下載 | 需要 |
|---|---|---|
| **Windows** | [⬇ 最新版](https://github.com/1cscar/autokey/releases/latest)，選 `autokey-<版本>-x64-setup.exe` | Windows 10 22H2 或 11（x64） |
| **Mac** | [⬇ 0.1.4](https://github.com/1cscar/autokey/releases/tag/mac-0.1.4)，選 `autokey-mac-0.1.4-installer.zip` | macOS 14 以上，Apple 晶片 |

「Code → Download ZIP」是原始碼，不是安裝檔。兩版各自更新，版本號不同。

以 [GNU AGPL 3.0](LICENSE) 開源，任何人都可以使用、修改、散布、自己建置部署。

> autokey 修改自 [BopoMola（善解輸入法）](https://github.com/Nanako0129/BopoMola)，選字引擎、詞庫與語言模型都來自該專案。兩者沒有隸屬關係，autokey 的問題請回報在這裡，不要回報給上游。
> 它也和 Linux 的鍵盤自動化工具 AutoKey 無關，只是同名。

## 功能

- **簡拼注音**：只打聲母或第一個注音就出候選詞，也可以打完整注音。
- **注音或拼音二選一**：標準、倚天、漢語拼音、雙拼；單按 `Shift` 切換中英文。
- **英文候選字**：打英文時補完單字、猜下一個字。
- **`Tab` 或 `→` 往右選字**，空白鍵送出，`Enter` 送出原文；只選前面一段時，剩下的留著繼續選。
- **三種按鍵習慣**（Windows）：手機式、微軟注音、Mac。
- **接管輸入法**（Windows，預設關）：打開後輸入法清單只留 autokey；打不了字時會自動換回微軟注音。
- **輸入內容不連網**：打的字、選字記憶都只存在本機。每天到 GitHub 看一次有沒有新版（可以在設定的「關於」關掉），不送出任何輸入內容，按下更新才會下載。

## 安裝

### Windows

需要 Windows 10 22H2 或 Windows 11（x64）。

1. 到 [Releases](https://github.com/1cscar/autokey/releases) 下載 `autokey-<版本>-x64-setup.exe`，可用同頁的 SHA-256 核對。
2. 執行安裝檔。安裝檔**沒有數位簽章**，Windows 可能跳出 SmartScreen 警告；不放心的話請照下面自己建置。
3. 按 `Win + 空白鍵` 切到 autokey。已經開著的程式要重開才會用到新版。

設定在開始功能表的「autokey 設定」。移除：Windows 設定 → 應用程式 → autokey。

### Mac

需要 macOS 14 以上與 Apple 晶片（M1 以後）；Intel Mac 不能用。

1. 下載 `autokey-mac-<版本>-installer.zip`，可用同頁的 SHA-256 核對，點兩下解壓縮。
2. 打開「安裝 autokey」。它**沒有 Apple 的開發者簽章**，第一次會被 macOS 擋下：先關掉警告，到「系統設定 → 隱私權與安全性」往下捲，按「強制打開」。不放心的話請照下面自己建置。
3. 照畫面安裝，再到「系統設定 → 鍵盤 → 輸入方式 → 編輯⋯」按「+」，選「繁體中文」裡的 autokey，按「加入」。
4. 從選單列的輸入法圖示、`Control + 空白鍵` 或地球鍵切到 autokey。

之後的新版本會自動通知，按一下就能更新；0.1.0 沒有這個功能，要手動裝一次新版。如果裝完後選單裡沒有 autokey，請重新開機。

設定在選單列 autokey 圖示的選單裡。移除：先在「輸入方式」移除 autokey，再刪掉 `~/Library/Input Methods/autokey.app`（裝給所有帳號的在 `/Library/Input Methods`）。

## 自己建置

### Windows

需要：

- Rust 1.99.1，加上 `i686-pc-windows-msvc` 目標與 `llvm-tools` 元件
- Visual Studio 2022 Build Tools（C++ 桌面開發、Windows SDK）
- PowerShell 7、WiX Toolset 3.14（`WIX` 環境變數指到它的資料夾）
- Git Bash 與已登入的 [GitHub CLI](https://cli.github.com/)（下載約 190 MB 的語言模型）

```bash
scripts/fetch-models.sh
```

```powershell
$env:SHANJIE_VERSION = '0.3.3'
./scripts/windows/build-msi.ps1 binaries -Out dist
./scripts/windows/build-msi.ps1 msi -Bin dist/bin -Out dist/autokey.msi
./scripts/windows/build-msi.ps1 setup -Msi dist/autokey.msi -Out dist/autokey-setup.exe
```

大量部署可以直接用 MSI 靜默安裝（系統管理員）：

```powershell
msiexec /i autokey.msi /qn /norestart
```

### Mac

需要 Xcode、Rust 1.99.1 與已登入的 GitHub CLI。

```bash
scripts/fetch-models.sh
SHANJIE_VERSION=0.1.4 make bundle BUNDLE_ID=io.github.1cscar.inputmethod.autokey
make installer
```

成品是 `build/安裝 autokey.app`。

測試與貢獻方式見 [CONTRIBUTING.md](CONTRIBUTING.md)，行為規格在 [docs/spec/](docs/spec/)。儲存庫裡的 Linux 程式是上游的，autokey 只建置與測試 Windows 版與 Mac 版。Mac 版和上游不同的地方見 [docs/spec/macos-autokey.md](docs/spec/macos-autokey.md)。程式檔名與部分內部名稱仍沿用上游的 `shanjie`。

## 授權

- **程式碼**：[AGPL-3.0-only](LICENSE)。散布修改版，或讓別人透過網路使用修改版，都要提供對應的原始碼。
- **上游程式**：BopoMola 原以 Apache-2.0 授權，聲明見 [NOTICE](NOTICE) 與 [LICENSES/BopoMola-Apache-2.0.txt](LICENSES/BopoMola-Apache-2.0.txt)。
- **詞庫、詞包與語言模型**：各自的授權（多為 CC BY-SA 4.0），逐檔列在 [LICENSES/data.md](LICENSES/data.md)。

本軟體不提供任何擔保。
