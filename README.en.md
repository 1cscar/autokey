<p align="center"><a href="README.md">繁體中文</a> · <b>English</b></p>

# autokey

A phone-style Zhuyin (Bopomofo) input method for Windows. Type only the first symbol of each syllable (`ㄇㄊ` gives 明天); English has candidates too. Everything runs on your computer, with no network access.

**[⬇ Download the installer](https://github.com/1cscar/autokey/releases/latest)** (`autokey-<version>-x64-setup.exe`; "Code → Download ZIP" is the source, not the installer)

Free software under the [GNU AGPL 3.0](LICENSE): anyone may use, change, share, build and deploy it.

> autokey is a modified version of [BopoMola](https://github.com/Nanako0129/BopoMola), which provides the decoding engine, dictionaries and language models. The projects are not affiliated; please report autokey problems here.
> It is also unrelated to AutoKey, the Linux desktop automation tool.

## Install

Windows 10 22H2 or Windows 11, x64. Download `autokey-<version>-x64-setup.exe` from [Releases](https://github.com/1cscar/autokey/releases), run it, then switch with `Win + Space`. The installer is **not code-signed**, so SmartScreen may warn; you can check the SHA-256 or build it yourself.

## Build

You need Rust 1.99.1 (with the `i686-pc-windows-msvc` target and `llvm-tools`), Visual Studio 2022 Build Tools (C++), PowerShell 7, WiX Toolset 3.14 (`WIX` points to it), Git Bash and a logged-in GitHub CLI.

```bash
scripts/fetch-models.sh
```

```powershell
$env:SHANJIE_VERSION = '0.3.1'
./scripts/windows/build-msi.ps1 binaries -Out dist
./scripts/windows/build-msi.ps1 msi -Bin dist/bin -Out dist/autokey.msi
./scripts/windows/build-msi.ps1 setup -Msi dist/autokey.msi -Out dist/autokey-setup.exe
```

Silent deployment: `msiexec /i autokey.msi /qn /norestart` as administrator. Only the Windows version is built and tested here; the macOS and Linux code is upstream's.

## License

- **Code**: [AGPL-3.0-only](LICENSE). It contains BopoMola code originally under Apache-2.0; see [NOTICE](NOTICE).
- **Dictionaries, word packs and models**: their own licenses, mostly CC BY-SA 4.0, listed per file in [LICENSES/data.md](LICENSES/data.md).

No warranty.
