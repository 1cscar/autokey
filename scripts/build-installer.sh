#!/bin/bash
# Build 安裝 autokey.app (docs/spec/install-and-update.md §5.2, §7.1, §7.2): the installer executable,
# Info.plist, localized names, the bundled install-ime.sh and the licenses. Never launches it.
#
#   scripts/build-installer.sh <out dir> [autokey-<version>-macos.zip]
#
# With the zip: it is copied into Resources/ and the bundle is ad-hoc signed (local and CI checks).
# Without it: an unsigned skeleton, which release.yml's sign job completes with the notarized zip
# (the sign job runs no repository code).
#
# Environment: SHANJIE_VERSION is required: the version of the input method build it wraps (the
# Makefile reads it from build/autokey.app, release.yml from the tag), so the version rule
# lives only in build-app.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
fail() { echo "error: $*" >&2; exit 1; }

[ "$#" -ge 1 ] && [ "$#" -le 2 ] || fail "usage: $0 <out dir> [autokey-<version>-macos.zip]"
OUT_DIR="$1"
ZIP="${2:-}"
# rm -rf below acts on $OUT_DIR/安裝 autokey.app: keep it inside the repository.
[[ -n "$OUT_DIR" && "$OUT_DIR" != /* && "/$OUT_DIR/" != */../* ]] || fail "the out dir must be a relative path inside the repository"

VERSION="${SHANJIE_VERSION:-}"
[ -n "$VERSION" ] || fail "SHANJIE_VERSION is required"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "version '$VERSION' is not MAJOR.MINOR.PATCH"
if [ -n "$ZIP" ]; then
  [ -f "$ZIP" ] || fail "$ZIP not found"
  # The installer finds the zip by its own version, so the name must match.
  [ "$(basename "$ZIP")" = "autokey-$VERSION-macos.zip" ] || fail "the zip must be named autokey-$VERSION-macos.zip"
fi

# docs/spec/install-and-update.md §5.6: the root stage accepts only the build in the zip, by the code directory hash of each architecture,
# linked in as __TEXT,__autokey_cdh. Without a zip the section says none, and "This Mac" then refuses.
HASH_FILE="$ROOT/macos/.build/autokey-installer-cdhash-$VERSION"
mkdir -p "$ROOT/macos/.build"
printf 'none' >| "$HASH_FILE"
if [ -n "$ZIP" ]; then
  UNZIPPED="$(mktemp -d)"
  trap 'rm -rf "$UNZIPPED"' EXIT
  ditto -x -k --noqtn "$ZIP" "$UNZIPPED"
  codesign --verify --strict --deep "$UNZIPPED/autokey.app" || fail "the app in $ZIP has no valid signature"
  HASHES=
  for arch in $(lipo -archs "$UNZIPPED/autokey.app/Contents/MacOS/autokey"); do
    H="$(codesign -dvvv --arch "$arch" "$UNZIPPED/autokey.app" 2>&1 | sed -n 's/^CDHash=//p')"
    [[ "$H" =~ ^[0-9a-f]{40}$ ]] || fail "no code directory hash for $arch"
    HASHES="$HASHES${HASHES:+ }$H"
  done
  printf '%s' "$HASHES" >| "$HASH_FILE"
fi

# docs/spec/install-and-update.md §5.6 step 6: the root stage accepts only the CFBundleVersion compiled into the
# installer executable (not its Info.plist), linked in as the __TEXT,__shanjie_ver section. The file name carries the
# version and the old executable is removed first, so the link never reuses an executable with another version.
BIN="$(swift build -c release --package-path macos --show-bin-path)/ShanjieInstaller"
VERSION_FILE="$ROOT/macos/.build/shanjie-installer-version-$VERSION"
mkdir -p "$ROOT/macos/.build"
printf '%s' "$VERSION" >| "$VERSION_FILE"
rm -f "$BIN"
swift build -c release --package-path macos --product ShanjieInstaller \
  -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __shanjie_ver -Xlinker "$VERSION_FILE" \
  -Xlinker -sectcreate -Xlinker __TEXT -Xlinker __autokey_cdh -Xlinker "$HASH_FILE"
[ -x "$BIN" ] || fail "the Swift build produced no installer executable"
[ "$(scripts/installer-version.sh "$BIN")" = "$VERSION" ] || fail "the installer executable does not carry version $VERSION"

mkdir -p "$ROOT/$OUT_DIR"
touch "$ROOT/$OUT_DIR/.metadata_never_index"
APP="$ROOT/$OUT_DIR/安裝 autokey.app"
rm -rf "$APP"
RES="$APP/Contents/Resources"
mkdir -p "$APP/Contents/MacOS" "$RES/zh-Hant.lproj" "$RES/en.lproj" "$RES/LICENSES"
cp "$BIN" "$APP/Contents/MacOS/autokey-installer"
# The debug map holds the paths of the machine that built it, with its account name (check: scripts/check-installer.sh).
strip -S "$APP/Contents/MacOS/autokey-installer"
cp scripts/install-ime.sh "$RES/install-ime.sh"
cp LICENSE NOTICE LICENSES/BopoMola-Apache-2.0.txt LICENSES/BopoMola-pinyin-Apache-2.0.txt "$RES/LICENSES/"
cp LICENSES/McBopomofo-MIT.txt LICENSES/data.md "$RES/LICENSES/"
scripts/compile-app-icon.sh "$RES"   # the app icon (docs/spec/macos-shell.md §1.4): Assets.car and AppIcon.icns

printf '"CFBundleName" = "%s";\n"CFBundleDisplayName" = "%s";\n' "安裝 autokey" "安裝 autokey" > "$RES/zh-Hant.lproj/InfoPlist.strings"
printf '"CFBundleName" = "%s";\n"CFBundleDisplayName" = "%s";\n' "autokey Installer" "autokey Installer" > "$RES/en.lproj/InfoPlist.strings"

# Bundle ID deliberately outside the input method's prefix (docs/spec/install-and-update.md §5.1).
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>autokey-installer</string>
  <key>CFBundleIdentifier</key><string>io.github.1cscar.autokey.installer</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>autokey Installer</string>
  <key>CFBundleDisplayName</key><string>安裝 autokey</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSHasLocalizedDisplayName</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist" >/dev/null

if [ -n "$ZIP" ]; then
  cp "$ZIP" "$RES/autokey-$VERSION-macos.zip"
  # Ad-hoc, hardened runtime, no entitlements; no --deep: the zip is a resource, not nested code.
  codesign --force --sign - --options runtime "$APP"
  codesign --verify --strict --deep "$APP"
  echo "built $APP ($VERSION, ad-hoc, with autokey-$VERSION-macos.zip)"
else
  echo "built $APP ($VERSION, unsigned skeleton without the input method zip)"
fi
