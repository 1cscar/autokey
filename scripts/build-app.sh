#!/bin/bash
# Build the input method bundle (docs/spec/macos-shell.md §1, §1.2, docs/spec/install-and-update.md §2.3, §2.1, §2.6, §6.1, §2.2–§2.4): the Rust
# core, the Swift shell and the bundle with its data, model and licenses, then an ad-hoc signature with the three App Sandbox
# entitlements on the input method only. Used locally and in CI; it never touches a keychain, installs or launches the app.
#
#   scripts/build-app.sh
#
# Environment (all optional):
#   SHANJIE_VERSION  e.g. 0.1.0; otherwise the newest git tag (mac-0.1.0 -> 0.1.0), otherwise 0.0.0
#   BUNDLE_ID        default io.github.1cscar.inputmethod.autokey.dev, the development ID (docs/spec/install-and-update.md §2.1, §2.6, §6.1). The
#                    shipping ID io.github.1cscar.inputmethod.autokey is passed explicitly (
#                    `make bundle BUNDLE_ID=io.github.1cscar.inputmethod.autokey`). The ID alone decides:
#                      shipping ID  autokey.app
#                      any other    autokey-dev.app
#                    The input mode ID, the connection name, the settings program's bundle ID (<ID>.settings), the preferences domain and
#                    the sandbox container all follow the ID.
#   OUT_DIR          default build, relative to the repository; the app is $OUT_DIR/<folder above>
#   AUTOKEY_UPDATES  1: the published build (scripts/package-release.sh), which autokey 更新.app keeps up to date. Needs the shipping ID.
#                    Unset, the bundle has no feed and nothing replaces it (docs/spec/macos-autokey.md §2).
#   AUTOKEY_UPDATE_TEST_FEED, AUTOKEY_UPDATE_TEST_KEY
#                    both or neither: a feed on this Mac (http://127.0.0.1) and a throwaway key, for the update drill. Refused with the shipping ID.
#   SHANJIE_TIMING   1: the timing build (docs/spec/semantic-rerank.md §8.6), compiled with -DSHANJIE_TIMING. A measuring build
#                    never ships. Unset, the swift build command is the same as without it.
#
# The folder name is the user-facing name; the executable (Contents/MacOS/autokey), the bundle ID and
# the release asset (autokey-<version>-macos.zip) keep the ASCII name.
set -euo pipefail

# The feed of the published builds; its key is macos/update-key.pub. scripts/check-app.sh has its own copy of the address.
FEED_URL='https://raw.githubusercontent.com/1cscar/autokey/autokey/macos/updates.xml'
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
fail() { echo "error: $*" >&2; exit 1; }

# Contract ITEM-E §3.7 F9(d): refuse caller-supplied RUSTFLAGS / CARGO_ENCODED_RUSTFLAGS (which could smuggle cfg flags).
[ -z "${RUSTFLAGS:-}" ] && [ -z "${CARGO_ENCODED_RUSTFLAGS:-}" ] \
  || fail "RUSTFLAGS and CARGO_ENCODED_RUSTFLAGS must be unset when building the app"

# The model is not in git (docs/spec/models.md); check it before spending time on the build.
[ -f data/lm/bigram.sjlm ] || fail "data/lm/bigram.sjlm is missing. Download the sj-lm-7-9.7m release asset:
  gh release download sj-lm-7-9.7m -R Nanako0129/BopoMola -p bigram.sjlm -D data/lm"
shasum -a 256 -c data/bigram.sjlm.sha256 >/dev/null \
  || fail "data/lm/bigram.sjlm does not match data/bigram.sjlm.sha256; download sj-lm-7-9.7m again"
[ -f data/lm/classes.sjc ] || fail "data/lm/classes.sjc is missing (the word-class term of the model, S2k). Download the sj-wc-6-512c release asset:
  gh release download sj-wc-6-512c -R Nanako0129/BopoMola -p classes.sjc -D data/lm"
shasum -a 256 -c data/classes.sjc.sha256 >/dev/null \
  || fail "data/lm/classes.sjc does not match data/classes.sjc.sha256; download sj-wc-6-512c again"
# The Kneser-Ney side file (docs/spec/decoder.md §3.3): bound to sj-lm-7-9.7m's hash; the core turns the term on
# when it sits beside the model, and the small model below records its SHA-256.
[ -f data/lm/kn.sjkn ] || fail "data/lm/kn.sjkn is missing (the Kneser-Ney side file of the model). Download the sj-kn-2-397k release asset:
  gh release download sj-kn-2-397k -R Nanako0129/BopoMola -p kn.sjkn -D data/lm"
shasum -a 256 -c data/kn.sjkn.sha256 >/dev/null \
  || fail "data/lm/kn.sjkn does not match data/kn.sjkn.sha256; download sj-kn-2-397k again"
# The small model behind 語意校正 (docs/spec/semantic-rerank.md §8.3), paired with sj-lm-7-9.7m's and sj-kn-2-397k's hashes (SJTL0006).
[ -f data/lm/tinylm.sjtl ] || fail "data/lm/tinylm.sjtl is missing (the small model of 語意校正, S7c). Download the sj-sr-10-31m release asset (會意 SJ-SR-10-31M):
  gh release download sj-sr-10-31m -R Nanako0129/BopoMola -p tinylm.sjtl -D data/lm"
shasum -a 256 -c data/tinylm.sjtl.sha256 >/dev/null \
  || fail "data/lm/tinylm.sjtl does not match data/tinylm.sjtl.sha256; download sj-sr-10-31m (會意 SJ-SR-10-31M) again"
# The trigram table of the formal profile (docs/spec/decoder.md §3.4): bound to the bigram model's hash; the core loads it from beside the model.
[ -f data/lm/trigram.sjt3 ] || fail "data/lm/trigram.sjt3 is missing (the trigram table of the formal profile). Download the sj-cx-3-7.7m release asset:
  gh release download sj-cx-3-7.7m -R Nanako0129/BopoMola -p trigram.sjt3 -D data/lm"
shasum -a 256 -c data/trigram.sjt3.sha256 >/dev/null \
  || fail "data/lm/trigram.sjt3 does not match data/trigram.sjt3.sha256; download sj-cx-3-7.7m again"
# The trigram table of the chat profile (docs/spec/decoder.md §3.6): bound to the same bigram.sjlm; the core loads it from beside the model too, and a
# missing one would silently leave chat on the bigram.
[ -f data/lm/trigram-chat.sjt3 ] || fail "data/lm/trigram-chat.sjt3 is missing (the trigram table of the chat profile, docs/spec/decoder.md §3.4). Download the sj-cx-3-950k release asset:
  gh release download sj-cx-3-950k -R Nanako0129/BopoMola -p trigram-chat.sjt3 -D data/lm"
shasum -a 256 -c data/trigram-chat.sjt3.sha256 >/dev/null \
  || fail "data/lm/trigram-chat.sjt3 does not match data/trigram-chat.sjt3.sha256; download sj-cx-3-950k again"
# The colloquial table of the chat rerank (docs/spec/semantic-rerank.md §4.6) and the list that attributes the public sentences
# its counts come from (docs/spec/semantic-rerank.md §4.7): both are assets of the data release sj-cl-2-69k, and both must match the hashes recorded in git.
[ -f data/lm/colloquial.sjlm ] || fail "data/lm/colloquial.sjlm is missing (the colloquial table, 常談). Download the sj-cl-2-69k release assets:
  gh release download sj-cl-2-69k -R Nanako0129/BopoMola -p colloquial.sjlm -p colloquial-attribution.tsv -D data/lm"
[ -s data/lm/colloquial-attribution.tsv ] || fail "data/lm/colloquial-attribution.tsv is missing or empty (the attribution list of the colloquial table). Download the sj-cl-2-69k release assets:
  gh release download sj-cl-2-69k -R Nanako0129/BopoMola -p colloquial.sjlm -p colloquial-attribution.tsv -D data/lm"
shasum -a 256 -c data/colloquial.sjlm.sha256 data/colloquial-attribution.tsv.sha256 >/dev/null \
  || fail "data/lm/colloquial.sjlm or colloquial-attribution.tsv does not match its data/*.sha256; download sj-cl-2-69k again"
# The one list of bundled models and their About-page names (docs/spec/models.md): hashes against data/*.sha256 and data/lm.
scripts/check-models.sh build "$ROOT" || exit 1
# The lexicon, pack and licence files every package carries: scripts/bundled-data.txt is the one list (LINUX-C9a §2.2 item 6).
BUNDLED=()
for manifest in scripts/bundled-data.txt scripts/bundled-data-macos.txt; do
  while IFS=$'\t' read -r kind f; do
    case "$kind" in '' | '#'*) continue ;; lexicon | pack | license | resource) ;; *) fail "$manifest: unknown kind '$kind'" ;; esac
    [ -f "$f" ] || fail "$f is missing"
    BUNDLED+=("$kind" "$f")
  done < "$manifest"
done
[ "${#BUNDLED[@]}" -gt 0 ] || fail "scripts/bundled-data.txt lists no file"

SHIPPING_ID=io.github.1cscar.inputmethod.autokey
BUNDLE_ID="${BUNDLE_ID:-$SHIPPING_ID.dev}"
[[ "$BUNDLE_ID" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || fail "BUNDLE_ID '$BUNDLE_ID' is not a reverse-DNS identifier"
# docs/spec/install-and-update.md §2.1, §2.6, §6.1: the names by ID (scripts/check-app.sh and install-ime.sh use the same table). The base display
# name must equal the folder name.
if [ "$BUNDLE_ID" = "$SHIPPING_ID" ]; then
  NAME_ZH=autokey NAME_EN=autokey
else
  NAME_ZH=autokey-dev NAME_EN="autokey-dev"
fi
OUT_DIR="${OUT_DIR:-build}"
# rm -rf below acts on $OUT_DIR/<name>.app: keep it inside the repository.
[[ -n "$OUT_DIR" && "$OUT_DIR" != /* && "/$OUT_DIR/" != */../* ]] || fail "OUT_DIR must be a relative path inside the repository"

VERSION="${SHANJIE_VERSION:-}"
if [ -z "$VERSION" ]; then
  VERSION="$(git tag --list 'mac-[0-9]*' --sort=-v:refname 2>/dev/null | head -n 1 || true)"
  VERSION="${VERSION#mac-}"
fi
VERSION="${VERSION:-0.0.0}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "version '$VERSION' is not MAJOR.MINOR.PATCH"

FEED= KEY=
if [ -n "${AUTOKEY_UPDATE_TEST_FEED:-}${AUTOKEY_UPDATE_TEST_KEY:-}" ]; then
  [ "$BUNDLE_ID" != "$SHIPPING_ID" ] && [ -z "${AUTOKEY_UPDATES:-}" ] || fail "the update drill needs a development bundle ID"
  [[ "${AUTOKEY_UPDATE_TEST_FEED:-}" =~ ^http://127\.0\.0\.1:[0-9]+/[A-Za-z0-9._/-]+$ ]] || fail "AUTOKEY_UPDATE_TEST_FEED is not on http://127.0.0.1"
  FEED="$AUTOKEY_UPDATE_TEST_FEED" KEY="${AUTOKEY_UPDATE_TEST_KEY:-}"
  [ "$KEY" != "$(cat macos/update-key.pub)" ] || fail "the update drill must not use the published key"
elif [ -n "${AUTOKEY_UPDATES:-}" ]; then
  [ "$AUTOKEY_UPDATES" = 1 ] || fail "AUTOKEY_UPDATES must be 1 or unset"
  [ "$BUNDLE_ID" = "$SHIPPING_ID" ] || fail "AUTOKEY_UPDATES=1 needs BUNDLE_ID=$SHIPPING_ID"
  FEED="$FEED_URL" KEY="$(cat macos/update-key.pub)"
fi
UPDATE_KEYS=
if [ -n "$FEED" ]; then
  [[ "$KEY" =~ ^[A-Za-z0-9+/]{43}=$ ]] || fail "the update key is not 44 base64 characters"
  # The feed and the notes are signed as well as the download, which is checked before it is opened; only a press installs; no packages.
  UPDATE_KEYS="  <key>SUFeedURL</key><string>$FEED</string>
  <key>SUPublicEDKey</key><string>$KEY</string>
  <key>SURequireSignedFeed</key><true/>
  <key>SUVerifyUpdateBeforeExtraction</key><true/>
  <key>SUAllowsKeyRotationBeforeExtraction</key><false/>
  <key>SUAllowsPackageUpdates</key><false/>
  <key>SUAllowsAutomaticUpdates</key><false/>
  <key>SUEnableAutomaticChecks</key><false/>
  <key>SUEnableSystemProfiling</key><false/>"
fi

TIMING_FLAGS=()
case "${SHANJIE_TIMING:-}" in
  "") ;;
  1) [ "$BUNDLE_ID" != "$SHIPPING_ID" ] || fail "SHANJIE_TIMING needs a development bundle ID: a measuring build never ships"
     TIMING_FLAGS=(-Xswiftc -DSHANJIE_TIMING) ;;
  *) fail "SHANJIE_TIMING must be 1 or unset" ;;
esac

cargo build --release --locked -p core
# The evaluation CLI builds lexicon-core.sjlx, predidx-core.sjpi and bigram.sjli below (docs/spec/lexicon-binary.md §7, docs/spec/prediction-index-binary.md §5,
# docs/spec/models.md §2.4); scripts/check-app.sh rebuilds them with the same binary.
cargo build --release --locked -p cli --bin shanjie-eval
# --force-resolved-versions: Sparkle exactly as macos/Package.resolved pins it.
swift build -c release --package-path macos --force-resolved-versions ${TIMING_FLAGS[@]+"${TIMING_FLAGS[@]}"}
BIN_DIR="$(swift build -c release --package-path macos --show-bin-path)"
BIN="$BIN_DIR/Shanjie"
[ -x "$BIN" ] || fail "the Swift build produced no executable"

mkdir -p "$ROOT/$OUT_DIR"
# Keeps Spotlight and LaunchServices from indexing local bundles, so the system never finds (or
# launches) a build/ copy of the input method by its bundle ID.
touch "$ROOT/$OUT_DIR/.metadata_never_index"
APP="$ROOT/$OUT_DIR/$NAME_ZH.app"
# Both folder names, not only this ID's: a bundle left from a build with the other ID would otherwise sit next to this one
# and be checked, wrapped by `make installer` or run by mistake.
rm -rf "$ROOT/$OUT_DIR/autokey.app" "$ROOT/$OUT_DIR/autokey-dev.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/zh-Hant.lproj" "$APP/Contents/Resources/en.lproj" \
  "$APP/Contents/Resources/LICENSES"
cp "$BIN" "$APP/Contents/MacOS/autokey"
# The debug map holds the paths of the machine that built it, with its account name (check: scripts/check-app.sh check 2).
strip -S "$APP/Contents/MacOS/autokey"

ENABLE="$APP/Contents/Helpers/autokey"
[ -x "$BIN_DIR/ShanjieEnable" ] || fail "the Swift build produced no ShanjieEnable executable"
mkdir -p "$APP/Contents/Helpers"
install -m 755 "$BIN_DIR/ShanjieEnable" "$ENABLE"
strip -S "$ENABLE"
# autokey 設定.app (docs/spec/macos-shell.md §9.1, SETTINGS-PROC-1): the settings window in its own process, started by the input method
# with posix_spawn. LSUIElement; sandboxed with only app-sandbox and inherit (it takes the input method's sandbox), signed with the
# identifier $BUNDLE_ID.settings. No core: the executable does not link it (check-app.sh asserts it).
SETTINGS_APP="$APP/Contents/Helpers/autokey 設定.app"
[ -x "$BIN_DIR/ShanjieSettings" ] || fail "the Swift build produced no ShanjieSettings executable"
mkdir -p "$SETTINGS_APP/Contents/MacOS"
install -m 755 "$BIN_DIR/ShanjieSettings" "$SETTINGS_APP/Contents/MacOS/autokey-settings"
strip -S "$SETTINGS_APP/Contents/MacOS/autokey-settings"
# autokey 更新.app (docs/spec/macos-autokey.md §2): not sandboxed, and the only program here that connects. Its Info.plist names no feed and
# no key: it takes them from the input method that contains it. Sparkle's XPC services are for sandboxed programs, so they are left out.
UPDATER="$APP/Contents/Helpers/autokey 更新.app"
FRAMEWORK="$UPDATER/Contents/Frameworks/Sparkle.framework"
[ -x "$BIN_DIR/ShanjieUpdater" ] && [ -d "$BIN_DIR/Sparkle.framework" ] || fail "the Swift build produced no updater"
mkdir -p "$UPDATER/Contents/MacOS" "$UPDATER/Contents/Resources" "$UPDATER/Contents/Frameworks"
install -m 755 "$BIN_DIR/ShanjieUpdater" "$UPDATER/Contents/MacOS/autokey-updater"
strip -S "$UPDATER/Contents/MacOS/autokey-updater"
ditto "$BIN_DIR/Sparkle.framework" "$FRAMEWORK"
rm -rf "$FRAMEWORK/Versions/B/XPCServices" "$FRAMEWORK/XPCServices"
[ -e "$FRAMEWORK/Versions/B/Autoupdate" ] && [ -d "$FRAMEWORK/Versions/B/Updater.app" ] || fail "Sparkle's layout changed"
# One ID per build, in both Info.plists: the handshake refuses a settings program from another build (an input method still running
# from before an update). Not a security measure; holding the two pipes is the only authentication (docs/spec/macos-shell.md §9.4).
BUILD_ID="$(uuidgen)"

RES="$APP/Contents/Resources"
# The lexicon and the optional word packs, as scripts/bundled-data.txt lists them (the comments there say what each file is): lexicon files in
# Resources, pack files in Resources/packs (the shell passes Resources/packs to shanjie_engine_new_packs). Licences go in below.
# digits.tsv is copied in this loop before lexicon-core.sjlx is built: the lexicon file carries the digit table (docs/spec/lexicon-binary.md §5).
mkdir -p "$RES/packs"
for ((i = 0; i < ${#BUNDLED[@]}; i += 2)); do
  case "${BUNDLED[i]}" in lexicon | resource) cp "${BUNDLED[i+1]}" "$RES/" ;; pack) cp "${BUNDLED[i+1]}" "$RES/packs/" ;; esac
done
# lexicon-core.sjlx: the always-on lexicon precompiled from the four texts and variant-order.tsv just copied, and the digit table of the digits.tsv
# just copied (docs/spec/lexicon-binary.md §7). Optional for the core (without it the engine builds the lexicon and the digit table from the texts, and
# nothing says so), so check-app.sh requires it and rebuilds it to compare.
target/release/shanjie-eval lexbin build --lexicon "$RES" --out "$RES/lexicon-core.sjlx"
# predidx-core.sjpi: the prediction index of that lexicon (docs/spec/prediction-index-binary.md §5), bound to the .sjlx just built and to data/lm/bigram.sjlm, the
# file this script has just hashed against data/bigram.sjlm.sha256 and copies below. Optional for the core (without it the engine builds the index at run
# time, and nothing says so), so check-app.sh requires it and rebuilds it to compare.
target/release/shanjie-eval predidx build --lexicon "$RES" --lm data/lm/bigram.sjlm --out "$RES/predidx-core.sjpi"
while IFS=$'\t' read -r mf _; do cp -L "data/lm/$mf" "$RES/"; done < data/models.tsv   # -L: the worktree's model may be a symlink; models.tsv is the one list
# bigram.sjli: the word offsets and back-off weights of the bigram.sjlm just copied (the file this script hashed against data/bigram.sjlm.sha256), precompiled
# beside it (docs/spec/models.md §2.4). Not a model (no row in models.tsv): derived from one. Optional for the core (without it the engine builds the two
# tables on the heap at load time, and nothing says so), so check-app.sh requires it and rebuilds it to compare.
target/release/shanjie-eval lmidx build --lm "$RES/bigram.sjlm" --out "$RES/bigram.sjli"
cp data/models.tsv "$RES/"
swift scripts/make-icon.swift "$RES/autokey.tiff"
scripts/compile-app-icon.sh "$RES"   # the app icon (docs/spec/macos-shell.md §1.4): Assets.car and AppIcon.icns
cp "$RES/AppIcon.icns" "$UPDATER/Contents/Resources/"
# LSUIElement: a check that finds nothing shows nothing, not even in the Dock.
cat > "$UPDATER/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <!-- Without these Sparkle's windows would be in English. -->
  <key>CFBundleLocalizations</key><array><string>zh-Hant</string><string>en</string></array>
  <key>CFBundleAllowMixedLocalizations</key><true/>
  <key>CFBundleExecutable</key><string>autokey-updater</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID.updater</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>autokey 更新</string>
  <key>CFBundleDisplayName</key><string>autokey 更新</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
EOF
plutil -lint "$UPDATER/Contents/Info.plist" >/dev/null
cat > "$SETTINGS_APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>zh-Hant</string>
  <key>CFBundleExecutable</key><string>autokey-settings</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID.settings</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>autokey 設定</string>
  <key>CFBundleDisplayName</key><string>autokey 設定</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>ShanjieBuildID</key><string>$BUILD_ID</string>
</dict>
</plist>
EOF
plutil -lint "$SETTINGS_APP/Contents/Info.plist" >/dev/null

# The licence files of scripts/bundled-data.txt (-L: the worktree's colloquial-attribution.tsv may be a symlink), then the attribution file
# (scripts/attribution.sh: the one copy of its text, shared with the Linux packages and the Windows installer).
for ((i = 0; i < ${#BUNDLED[@]}; i += 2)); do
  case "${BUNDLED[i]}" in license) cp -L "${BUNDLED[i+1]}" "$RES/LICENSES/" ;; esac
done
scripts/attribution.sh > "$RES/LICENSES/CC-BY-SA-4.0-attribution.txt"
# Apache-2.0 section 4: whoever receives the program gets the notice and BopoMola's licence.
cp NOTICE LICENSES/BopoMola-Apache-2.0.txt LICENSES/BopoMola-pinyin-Apache-2.0.txt LICENSES/Sparkle-MIT.txt "$RES/LICENSES/"

# One input mode (docs/spec/macos-shell.md §7); the keyboard layout is chosen in its menu, not by mode.
MODE="$BUNDLE_ID.zhuyin"
strings_for() {  # strings_for <lproj> <name>
  cat > "$RES/$1/InfoPlist.strings" <<EOF
"CFBundleName" = "$2";
"CFBundleDisplayName" = "$2";
"$MODE" = "$2";
EOF
}
strings_for zh-Hant.lproj "$NAME_ZH"
strings_for en.lproj "$NAME_EN"

mode() {
  cat <<EOF
      <key>$1</key>
      <dict>
        <key>TISIntendedLanguage</key><string>zh-Hant</string>
        <key>TISIconIsTemplate</key><true/>
        <key>tsInputModeAlternateMenuIconFileKey</key><string>autokey.tiff</string>
        <key>tsInputModeCharacterRepertoireKey</key><array><string>Hant</string><string>Han</string></array>
        <key>tsInputModeDefaultStateKey</key><true/>
        <key>tsInputModeIsVisibleKey</key><true/>
        <key>tsInputModeMenuIconFileKey</key><string>autokey.tiff</string>
        <key>tsInputModePaletteIconFileKey</key><string>autokey.tiff</string>
        <key>tsInputModePrimaryInScriptKey</key><true/>
        <key>tsInputModeScriptKey</key><string>smTradChinese</string>
      </dict>
EOF
}

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>autokey</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$NAME_EN</string>
  <!-- Finder applies the localized names only when this base display name equals the folder name
       ($NAME_ZH.app); the English name comes from en.lproj. Unverified on a real system. -->
  <key>CFBundleDisplayName</key><string>$NAME_ZH</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIconName</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>LSHasLocalizedDisplayName</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>InputMethodConnectionName</key><string>${BUNDLE_ID}_Connection</string>
  <key>InputMethodServerControllerClass</key><string>ShanjieInputController</string>
  <key>InputMethodServerDelegateClass</key><string>ShanjieInputController</string>
  <key>TICapsLockLanguageSwitchCapable</key><false/>
  <key>TISInputSourceID</key><string>$BUNDLE_ID</string>
  <key>TISIntendedLanguage</key><string>zh-Hant</string>
  <key>ShanjieBuildID</key><string>$BUILD_ID</string>
$UPDATE_KEYS
  <key>tsInputMethodCharacterRepertoireKey</key><array><string>Hant</string></array>
  <key>tsInputMethodIconFileKey</key><string>autokey.tiff</string>
  <key>ComponentInputModeDict</key>
  <dict>
    <key>tsInputModeListKey</key>
    <dict>
$(mode "$MODE")
    </dict>
    <key>tsVisibleInputModeOrderedArrayKey</key>
    <array>
      <string>$MODE</string>
    </array>
  </dict>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist" >/dev/null

# No container-migration.plist: autokey has no earlier version whose data the system should move, and the folder upstream lists
# (Application Support/shanjie) belongs to BopoMola (docs/spec/install-and-update.md §2.1).

# docs/spec/install-and-update.md §2.3, §2.2, §3.6: exactly three entitlements, derived from BUNDLE_ID: the
# sandbox (without network.client, so the system refuses every connection), read-only access to the file the user picks in the open panel (the 雙拼 custom scheme
# import, docs/spec/macos-shell.md §9.3) and the IMK connection name (must equal InputMethodConnectionName above). Checked by
# scripts/check-entitlements.sh; release.yml signs with its own literals. The file stays next to the app
# in $OUT_DIR (ignored by git).
ENTITLEMENTS="$ROOT/$OUT_DIR/.entitlements-$BUNDLE_ID.plist"
cat > "$ENTITLEMENTS" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.app-sandbox</key><true/>
  <key>com.apple.security.files.user-selected.read-only</key><true/>
  <key>com.apple.security.temporary-exception.mach-register.global-name</key>
  <array>
    <string>${BUNDLE_ID}_Connection</string>
  </array>
</dict>
</plist>
PLIST
plutil -lint "$ENTITLEMENTS" >/dev/null
# autokey 設定.app: exactly the sandbox and inherit (it runs in the input method's sandbox). check-entitlements.sh compares the set.
SETTINGS_ENTITLEMENTS="$ROOT/$OUT_DIR/.entitlements-$BUNDLE_ID.settings.plist"
cat > "$SETTINGS_ENTITLEMENTS" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.app-sandbox</key><true/>
  <key>com.apple.security.inherit</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$SETTINGS_ENTITLEMENTS" >/dev/null

# Every file readable by others and none writable by group or others (cp keeps a source file's 0600 and a umask may leave
# group write; a root-owned bundle in /Library must load for the user and must not be changeable by anyone else,
# docs/spec/install-and-update.md §2.4, §2.5, §7.2); check-app.sh asserts both.
chmod -R a+rX,go-w "$APP"

# Ad-hoc, inside out, never --deep (docs/spec/install-and-update.md §2.5): the updater's parts, the helpers, then the input method. No hardened
# runtime: with it the system refuses an ad-hoc framework, which has no team to compare.
for code in "$FRAMEWORK/Versions/B/Autoupdate" "$FRAMEWORK/Versions/B/Updater.app" "$FRAMEWORK" "$UPDATER"; do
  codesign --force --sign - "$code"
done
codesign --force --sign - --identifier "$BUNDLE_ID.enable" "$ENABLE"
codesign --force --sign - --entitlements "$SETTINGS_ENTITLEMENTS" "$SETTINGS_APP"
codesign --force --sign - --entitlements "$ENTITLEMENTS" "$APP"
codesign --verify --strict --deep "$APP"
echo "built $APP ($BUNDLE_ID $VERSION, ad-hoc, updates: ${FEED:-none})"
