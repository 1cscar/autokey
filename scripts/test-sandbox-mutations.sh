#!/bin/bash
# docs/spec/install-and-update.md §10.2 step 8, docs/spec/install-and-update.md §2.4, §2.5, §7.2, §10.1, §10.3: copies of the shipping-ID build,
# each changed one way and re-signed ad-hoc, against scripts/check-entitlements.sh and scripts/check-app.sh (SKIP_RUN=1:
# checks 2 and 3 only). One mutation per assertion of docs/spec/install-and-update.md §2.4, §2.5, §7.2 (Team and hardened runtime are not
# checked on the ad-hoc build). Nothing is ever launched; the copies live in a temporary directory that is removed at the end.
# Runs locally and in CI.
#
#   scripts/test-sandbox-mutations.sh [build/autokey.app]
#
# Expected:
#   1 re-signed without --preserve-metadata           check-entitlements.sh fails (the entitlements are gone)
#   2 re-signed with --preserve-metadata=entitlements check-entitlements.sh passes
#   3 one more entitlement                            check-entitlements.sh fails
#   4 network.client                                  check-entitlements.sh fails (the sandbox is what keeps the program off the network)
#   5 an .xpc in the bundle                           check-app.sh check 3 fails (no .xpc anywhere)
#   6 a Sparkle.framework of the input method's own   check-app.sh check 2 fails
#   7 another framework                               check-app.sh check 2 fails (no Frameworks folder)
#   8 another feed in the input method's Info.plist   check-app.sh check 2 fails
#  13 another update key there                        check-app.sh check 2 fails
#  14 entitlements on the updater                     check-app.sh check 3 fails
#  15 the updater gone                                check-app.sh check 3 fails
#   9 SUEnableAutomaticChecks in the settings one     check-app.sh check 2 fails
#  10 upstream's bundle ID inside an executable       check-app.sh check 2 fails
#  11 a container-migration.plist                     check-app.sh check 2 fails (it would move another program's data)
#  12 a home folder path in a file                   check-app.sh check 2 fails
#  17 another item in Contents/Helpers                check-app.sh check 3 fails (exactly the three helpers)
#  18 a file with mode 700                            check-app.sh check 3 fails (o+r)
#  19 a directory without o+x                         check-app.sh check 3 fails
#  20 an executable without o+x                       check-app.sh check 3 fails
#  21 a file with g+w                                 check-app.sh check 3 fails (no group or other write)
#  22 a setuid file                                   check-app.sh check 3 fails
#  23 a setgid file                                   check-app.sh check 3 fails
#  25 user-selected.read-write added (write access)   check-entitlements.sh fails (exactly three keys)
#  26 to 32 the enable helper: entitlements, gone, a link, a script, mode 750, two wrong identifiers: check 3 fails
#  33 network.client on autokey 設定.app              check-entitlements.sh fails (exactly app-sandbox and inherit)
#  34 autokey 設定.app gone                           check-app.sh check 3 fails (check-entitlements.sh: it is missing)
#  35 a different ShanjieBuildID in autokey 設定.app  check-app.sh check 3 fails (the handshake would refuse it)
#  36 autokey 設定.app signed as another identifier   check-app.sh check 3 fails
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="${1:-$ROOT/build/autokey.app}"
NAME="$(basename "$SRC")"
fail() { echo "FAIL: $*" >&2; exit 1; }
[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$SRC/Contents/Info.plist")" = io.github.1cscar.inputmethod.autokey ] \
  || fail "$SRC is not the shipping-ID build"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
# Before any copy exists: Spotlight and LaunchServices must not index the shipping-ID copies (as build-app.sh does for build/).
touch "$T/.metadata_never_index"

# APFS clones (cp -c) where the file system supports them, a full ditto otherwise.
copy() { mkdir -p "$T/$1"; cp -Rc "$SRC" "$T/$1/$NAME" 2>/dev/null || { rm -rf "${T:?}/$1/$NAME"; ditto "$SRC" "$T/$1/$NAME"; }; echo "$T/$1/$NAME"; }
ents() { codesign -d --entitlements - --xml "$1" 2>/dev/null > "$2"; plutil -lint "$2" >/dev/null; }
ent_fails() {  # ent_fails <n> <app> <message it must print>
  if "$ROOT/scripts/check-entitlements.sh" "$2" > "$T/$1.out" 2>&1; then cat "$T/$1.out"; fail "mutation $1: check-entitlements.sh passed"; fi
  grep -qF "$3" "$T/$1.out" || { cat "$T/$1.out"; fail "mutation $1: check-entitlements.sh failed for another reason"; }
  echo "mutation $1: check-entitlements.sh failed, as expected ($3)"
}
# app_fails <n> <app> <check that must fail> <message it must print>
app_fails() {
  local rc=0
  SKIP_RUN=1 EXPECTED_BUNDLE_ID=io.github.1cscar.inputmethod.autokey "$ROOT/scripts/check-app.sh" "$2" > "$T/$1.out" 2>&1 || rc=$?
  [ "$rc" -ne 0 ] || { cat "$T/$1.out"; fail "mutation $1: check-app.sh passed"; }
  grep -qF "$4" "$T/$1.out" || { cat "$T/$1.out"; fail "mutation $1: check-app.sh failed for another reason"; }
  if [ "$3" = 3 ]; then grep -qx 'check 2: ok' "$T/$1.out" || { cat "$T/$1.out"; fail "mutation $1: check 2 did not pass first"; }; fi
  ! grep -qx "check $3: ok" "$T/$1.out" || fail "mutation $1: check $3 passed"
  echo "mutation $1: check-app.sh check $3 failed, as expected ($4)"
}

# The original passes both, or the mutations below prove nothing.
"$ROOT/scripts/check-entitlements.sh" "$SRC" >/dev/null || fail "the unmodified build fails check-entitlements.sh"
SKIP_RUN=1 EXPECTED_BUNDLE_ID=io.github.1cscar.inputmethod.autokey "$ROOT/scripts/check-app.sh" "$SRC" > "$T/0.out" 2>&1 \
  || { cat "$T/0.out"; fail "the unmodified build fails check-app.sh checks 2 and 3"; }

A="$(copy 1)"; codesign --force --sign - "$A" 2>/dev/null
ent_fails 1 "$A" "carries no entitlements"

A="$(copy 2)"; codesign --force --sign - --preserve-metadata=entitlements "$A" 2>/dev/null
"$ROOT/scripts/check-entitlements.sh" "$A" > "$T/2.out" 2>&1 || { cat "$T/2.out"; fail "mutation 2: check-entitlements.sh failed"; }
echo "mutation 2: check-entitlements.sh passed, as expected"

A="$(copy 3)"; ents "$A" "$T/3.plist"
# PlistBuddy, not plutil: plutil reads the dots in an entitlement name as a key path.
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.cs.disable-library-validation bool true' "$T/3.plist"
codesign --force --sign - --entitlements "$T/3.plist" "$A" 2>/dev/null
ent_fails 3 "$A" "are not exactly the three keys"

A="$(copy 4)"; ents "$A" "$T/4.plist"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.network.client bool true' "$T/4.plist"
codesign --force --sign - --entitlements "$T/4.plist" "$A" 2>/dev/null
ent_fails 4 "$A" "are not exactly the three keys"

# From here on each mutation re-signs, inside out, what it touched and everything that contains it, keeping only the input
# method's entitlements, so only the mutation differs.
# A nested part that will not sign (5: an empty file named .xpc) is left as it is: check-app.sh must then fail on the
# mutation itself, and app_fails rejects a failure for any other reason.
sign() { codesign --force --sign - "$@" 2>/dev/null || true; }
resign_app() { codesign --force --sign - --preserve-metadata=entitlements "$1" 2>/dev/null; }
# A one-key entitlements file for 26.
printf '%s\n' '<?xml version="1.0" encoding="UTF-8"?>' \
  '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">' \
  '<plist version="1.0"><dict><key>com.apple.security.network.client</key><true/></dict></plist>' > "$T/one.plist"

A="$(copy 5)"; mkdir -p "$A/Contents/XPCServices"; touch "$A/Contents/XPCServices/Installer.xpc"; resign_app "$A" || true
app_fails 5 "$A" 3 "the bundle contains an .xpc"

A="$(copy 6)"; mkdir -p "$A/Contents/Frameworks/Sparkle.framework"
app_fails 6 "$A" 2 "Sparkle outside autokey 更新.app"

A="$(copy 7)"; mkdir -p "$A/Contents/Frameworks/Other.framework"
app_fails 7 "$A" 2 "the bundle has a Frameworks folder"

A="$(copy 8)"; plutil -remove SUFeedURL "$A/Contents/Info.plist" >/dev/null 2>&1 || true
plutil -insert SUFeedURL -string https://example.com/feed.xml "$A/Contents/Info.plist"
app_fails 8 "$A" 2 "the update keys are not exactly the published ones"

A="$(copy 13)"; plutil -remove SUPublicEDKey "$A/Contents/Info.plist" >/dev/null 2>&1 || true
plutil -insert SUPublicEDKey -string AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA= "$A/Contents/Info.plist"
app_fails 13 "$A" 2 "the update keys are not exactly the published ones"

A="$(copy 9)"; plutil -insert SUEnableAutomaticChecks -bool false "$A/Contents/Helpers/autokey 設定.app/Contents/Info.plist"
app_fails 9 "$A" 2 "sets SUEnableAutomaticChecks"

A="$(copy 10)"; printf 'com.nyanako.inputmethod.shanjie\0' >> "$A/Contents/Helpers/autokey"
app_fails 10 "$A" 2 "contains com.nyanako"

A="$(copy 11)"; printf '{}' > "$A/Contents/Resources/container-migration.plist"
app_fails 11 "$A" 2 "carries container-migration.plist"

A="$(copy 12)"; printf '/Users/%s/x' someone > "$A/Contents/Resources/note.txt"; resign_app "$A"
app_fails 12 "$A" 2 "carries a home folder path"

A="$(copy 17)"; ditto "$A/Contents/Helpers/autokey" "$A/Contents/Helpers/other"; resign_app "$A"
app_fails 17 "$A" 3 "Contents/Helpers is not exactly"

# Modes are not part of a code signature, so 18 to 23 need no re-signing.
A="$(copy 18)"; chmod 700 "$A/Contents/Resources/digits.tsv"
app_fails 18 "$A" 3 "a file in the bundle lacks o+r"

A="$(copy 19)"; chmod o-x "$A/Contents/Resources/packs"
app_fails 19 "$A" 3 "a directory in the bundle lacks o+x"

A="$(copy 20)"; chmod o-x "$A/Contents/MacOS/autokey"
app_fails 20 "$A" 3 "an executable in the bundle lacks o+x"

A="$(copy 21)"; chmod g+w "$A/Contents/Resources/digits.tsv"
app_fails 21 "$A" 3 "a file in the bundle is writable by group or others"

A="$(copy 22)"; chmod u+s "$A/Contents/MacOS/autokey"
app_fails 22 "$A" 3 "a file in the bundle is setuid or setgid"

A="$(copy 23)"; chmod g+s "$A/Contents/MacOS/autokey"
app_fails 23 "$A" 3 "a file in the bundle is setuid or setgid"

# The open panel's access stays read-only: the write variant next to the read-only key fails.
A="$(copy 25)"; ents "$A" "$T/25.plist"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.files.user-selected.read-write bool true' "$T/25.plist"
codesign --force --sign - --entitlements "$T/25.plist" "$A" 2>/dev/null
ent_fails 25 "$A" "are not exactly the three keys"

E=Contents/Helpers/autokey
A="$(copy 26)"; sign --entitlements "$T/one.plist" "$A/$E"; resign_app "$A"
app_fails 26 "$A" 3 "Helpers/autokey carries entitlements"

A="$(copy 27)"; rm "$A/$E"; resign_app "$A"
app_fails 27 "$A" 3 "Contents/Helpers is not exactly autokey, autokey 設定.app and autokey 更新.app"

A="$(copy 28)"; rm "$A/$E"; ln -s ../MacOS/autokey "$A/$E"; resign_app "$A"
app_fails 28 "$A" 3 "the enable helper is not a regular executable with mode 755"

A="$(copy 29)"; printf '#!/bin/sh\nexit 0\n' > "$A/$E"; chmod 755 "$A/$E"; sign "$A/$E"; resign_app "$A"
app_fails 29 "$A" 3 "the enable helper is not a Mach-O executable"

A="$(copy 30)"; chmod 750 "$A/$E"
app_fails 30 "$A" 3 "the enable helper is not a regular executable with mode 755"
A="$(copy 31)"; sign "$A/$E"; resign_app "$A"
app_fails 31 "$A" 3 "the enable helper's signing identifier is not io.github.1cscar.inputmethod.autokey.enable"
A="$(copy 32)"; sign --identifier io.github.1cscar.inputmethod.autokey "$A/$E"; resign_app "$A"
app_fails 32 "$A" 3 "the enable helper's signing identifier is not io.github.1cscar.inputmethod.autokey.enable"

# autokey 設定.app (docs/spec/macos-shell.md §9.1, §9.4): its own two entitlements, its place among the helpers, the build ID, its identifier.
SA="Contents/Helpers/autokey 設定.app"
sign_settings() { codesign --force --sign - --entitlements "$2" "${@:3}" "$1" 2>/dev/null || true; }
A="$(copy 33)"; ents "$A/$SA" "$T/33.plist"
/usr/libexec/PlistBuddy -c 'Add :com.apple.security.network.client bool true' "$T/33.plist"
sign_settings "$A/$SA" "$T/33.plist"; resign_app "$A"
ent_fails 33 "$A" "are not exactly app-sandbox and inherit"

A="$(copy 34)"; rm -rf "${A:?}/$SA"; resign_app "$A"
app_fails 34 "$A" 3 "Helpers/autokey 設定.app is missing"

A="$(copy 35)"; ents "$A/$SA" "$T/35.plist"
/usr/libexec/PlistBuddy -c 'Set :ShanjieBuildID other' "$A/$SA/Contents/Info.plist"
sign_settings "$A/$SA" "$T/35.plist"; resign_app "$A"
app_fails 35 "$A" 3 "ShanjieBuildID is missing or differs"

A="$(copy 36)"; ents "$A/$SA" "$T/36.plist"
sign_settings "$A/$SA" "$T/36.plist" --identifier io.github.1cscar.inputmethod.autokey.other; resign_app "$A"
app_fails 36 "$A" 3 "the settings program's signing identifier is not io.github.1cscar.inputmethod.autokey.settings"

UA="Contents/Helpers/autokey 更新.app"
A="$(copy 14)"; sign --entitlements "$T/one.plist" "$A/$UA"; resign_app "$A"
app_fails 14 "$A" 3 "autokey 更新.app carries entitlements"

A="$(copy 15)"; rm -rf "${A:?}/$UA"; resign_app "$A"
app_fails 15 "$A" 3 "Contents/Helpers is not exactly"

echo "sandbox mutations: all as expected"
