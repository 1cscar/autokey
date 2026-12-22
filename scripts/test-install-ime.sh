#!/bin/bash
# Exercises install-ime.sh's file handling without touching the real system (docs/spec/install-and-update.md):
# HOME points at a temporary directory and SHANJIE_INSTALL_FILES_ONLY=1, in
# which the script calls no lsregister, pkill or registration at all. That is checked, not assumed:
# SHANJIE_TEST_LSREGISTER and stand-ins for pkill and pgrep first on PATH record any call, and
# every case asserts none was made. The app is a stub whose executable only exits 1; it is never
# run.
#
#   scripts/test-install-ime.sh
set -euo pipefail

fail() { echo "FAIL: $*" >&2; exit 1; }
ROOT="$(cd "$(dirname "$0")/.." && pwd -P)"
T="$(mktemp -d)"
trap 'chmod -R u+w "$T" 2>/dev/null; rm -rf "$T"' EXIT
APP=autokey.app
DEV=autokey-dev.app
SHIPPING_ID=io.github.1cscar.inputmethod.autokey

# Stand-ins that only record their calls.
CALLS="$T/calls"
mkdir -p "$T/tools"
for tool in lsregister pkill pgrep; do
  printf '#!/bin/sh\necho "%s $*" >> "%s"\nexit 0\n' "$tool" "$CALLS" > "$T/tools/$tool"
  chmod +x "$T/tools/$tool"
done
no_calls() { [ ! -e "$CALLS" ] || fail "$1: the system was called: $(cat "$CALLS")"; }

# stub <dir> <marker> [bundle ID, default the shipping ID]: a minimal bundle whose executable
# refuses to run; install-ime.sh picks the destination from the ID (docs/spec/install-and-update.md §2.1, §2.6, §6.1).
stub() {
  mkdir -p "$1/Contents/MacOS"
  printf '#!/bin/sh\nexit 1\n' > "$1/Contents/MacOS/autokey"
  chmod +x "$1/Contents/MacOS/autokey"
  echo "$2" > "$1/Contents/marker"
  plutil -create xml1 "$1/Contents/Info.plist"
  plutil -insert CFBundleIdentifier -string "${3:-$SHIPPING_ID}" "$1/Contents/Info.plist"
  plutil -insert CFBundleExecutable -string autokey "$1/Contents/Info.plist"
}
# run <home> <source> [files-only value]. SYS is the stand-in for /Library/Input Methods (docs/spec/install-and-update.md), empty
# unless a case puts a copy there; install-ime.sh honours it only in files-only mode.
SYS="$T/system/Input Methods"
mkdir -p "$SYS"
run() {
  HOME="$1" SHANJIE_INSTALL_FILES_ONLY="${3-1}" SHANJIE_TEST_LSREGISTER="$T/tools/lsregister" SHANJIE_TEST_SYSTEM_IM="$SYS" \
    PATH="$T/tools:$PATH" "$ROOT/scripts/install-ime.sh" "$2"
}
marker() { cat "$1/Contents/marker"; }
no_staging() { ! ls -d "$1/Library/Input Methods"/.autokey-staging-* >/dev/null 2>&1; }

stub "$T/v1/$APP" v1
stub "$T/v2/$APP" v2

# Guard: without the files-only hook, a HOME other than the account's real home is refused before
# anything is copied, registered or stopped. The HOME is read-only, so if the HOME check ever
# regressed the script would fail creating its directory, before reaching the real lsregister
# (SHANJIE_TEST_LSREGISTER is ignored outside files-only mode); the message proves which check
# stopped it. The stub is signed, so the signature check (case 12) does not stop it first.
mkdir "$T/ro"
chmod 500 "$T/ro"
stub "$T/guard/$DEV" guard "$SHIPPING_ID.dev"
rm "$T/guard/$DEV/Contents/marker"
codesign --sign - "$T/guard/$DEV" 2>/dev/null
if err=$(run "$T/ro" "$T/guard/$DEV" "" 2>&1 >/dev/null); then fail "ran on a temporary HOME without the hook"; fi
grep -q "HOME is not this account's home directory" <<<"$err" || fail "the refusal did not come from the HOME check: $err"
[ -z "$(ls -A "$T/ro")" ] || fail "the refused run still created files"
no_calls refusal

H="$T/home"
IM="$H/Library/Input Methods"
mkdir "$H"

# 0. A failing copy on a fresh install leaves nothing installed (the staged copy may be partial).
stub "$T/bad0/$APP" bad0
chmod 000 "$T/bad0/$APP/Contents/marker"
if run "$H" "$T/bad0/$APP" >/dev/null 2>&1; then fail "fresh install from an unreadable source succeeded"; fi
chmod 644 "$T/bad0/$APP/Contents/marker"
[ ! -e "$IM/$APP" ] || fail "a failed fresh copy installed a partial bundle"
no_staging "$H" || fail "a failed fresh copy left a staging directory"
no_calls "failed fresh copy"

# 1. Fresh install: no previous version is kept.
run "$H" "$T/v1/$APP" >/dev/null
[ "$(marker "$IM/$APP")" = v1 ] || fail "fresh install did not place the bundle"
[ ! -e "$IM/.autokey-previous" ] || fail "fresh install kept a previous version"
no_staging "$H" || fail "fresh install left a staging directory"
no_calls "fresh install"

# 2. Overwrite: the new bundle is in place and the old one is kept as .autokey-previous.
run "$H" "$T/v2/$APP" >/dev/null
[ "$(marker "$IM/$APP")" = v2 ] || fail "reinstall did not replace the bundle"
[ "$(marker "$IM/.autokey-previous")" = v1 ] || fail "the previous version was not kept"
no_staging "$H" || fail "reinstall left a staging directory"
no_calls overwrite

# 2b. With the enable helper the two bundles change places in one step (docs/spec/macos-autokey.md §7), and there is no two-step warning. The
#     stand-in does what EnableCommand.swap does and records the call.
stub "$T/v3/$APP" v3
mkdir -p "$T/v3/$APP/Contents/Helpers"
cat > "$T/v3/$APP/Contents/Helpers/autokey" <<EOF
#!/usr/bin/env python3
import ctypes, sys
open("$T/swapped", "a").write(sys.argv[1] + "\n")
sys.exit(ctypes.CDLL(None).renamex_np(sys.argv[2].encode(), sys.argv[3].encode(), 2) != 0)
EOF
chmod +x "$T/v3/$APP/Contents/Helpers/autokey"
err=$(run "$H" "$T/v3/$APP" 2>&1 >/dev/null)
[ -z "$err" ] && [ "$(cat "$T/swapped")" = --swap ] || fail "the bundles were not exchanged in one step: $err"
[ "$(marker "$IM/$APP")" = v3 ] && [ "$(marker "$IM/.autokey-previous")" = v2 ] || fail "the exchange left the wrong bundles"
no_staging "$H" || fail "the exchange left a staging directory"
no_calls exchange
run "$H" "$T/v2/$APP" >/dev/null 2>&1

# 3. Reinstall from the installed copy itself: a real reinstall (the copy is staged first), so the
#    kept previous version is now that same v2.
run "$H" "$IM/$APP" >/dev/null
[ "$(marker "$IM/$APP")" = v2 ] || fail "reinstalling the installed copy broke it"
[ "$(marker "$IM/.autokey-previous")" = v2 ] || fail "reinstalling the installed copy did not run"
no_calls "reinstall from the installed copy"

# 4. A failing copy (an unreadable file in the source) stops at ditto and leaves everything as is.
stub "$T/bad/$APP" bad
chmod 000 "$T/bad/$APP/Contents/marker"
if err=$(run "$H" "$T/bad/$APP" 2>&1 >/dev/null); then fail "install from an unreadable source succeeded"; fi
chmod 644 "$T/bad/$APP/Contents/marker"
grep -q ditto <<<"$err" || fail "the failure did not come from the copy: $err"
[ "$(marker "$IM/$APP")" = v2 ] || fail "a failed copy changed the installed bundle"
[ "$(marker "$IM/.autokey-previous")" = v2 ] || fail "a failed copy changed the kept previous version"
no_staging "$H" || fail "a failed copy left a staging directory"
no_calls "failed copy"

# 5. A BopoMola install (upstream, same folder, other names and IDs) is not autokey's: an install leaves every file of it alone.
H="$T/upstream"
IM="$H/Library/Input Methods"
for n in shanjie.app 善解輸入法.app .shanjie-previous; do stub "$IM/$n" upstream com.example.upstream; done
usnap() { (cd "$IM" && find shanjie.app 善解輸入法.app .shanjie-previous -type f -exec shasum -a 256 {} + | sort); }
before=$(usnap)
run "$H" "$T/v1/$APP" >/dev/null
run "$H" "$T/v2/$APP" >/dev/null
[ "$(marker "$IM/$APP")" = v2 ] && [ "$(marker "$IM/.autokey-previous")" = v1 ] || fail "the install next to BopoMola did not finish"
[ "$(usnap)" = "$before" ] || fail "installing autokey changed the BopoMola install"
no_calls "install next to BopoMola"

# 8. Files-only and skip-register together (the installer's variable must not defeat the test
#    hook): files-only still decides, so the run ends at the files-only line, before step 3.
H="$T/both-flags"
IM="$H/Library/Input Methods"
mkdir -p "$H"
out=$(SHANJIE_INSTALL_SKIP_REGISTER=1 run "$H" "$T/v1/$APP")
grep -q '^files only: installed to ' <<<"$out" || fail "skip-register changed the files-only exit: $out"
! grep -q 'registration skipped' <<<"$out" || fail "skip-register ran past the files-only hook: $out"
[ "$(marker "$IM/$APP")" = v1 ] || fail "files-only with skip-register did not install"
no_calls "files-only with skip-register"

# 9. docs/spec/install-and-update.md §2.1, §2.6, §6.1: a development build next to an installed shipping copy goes to
#    autokey-dev.app and keeps its own previous version; the shipping copy and its kept previous
#    version stay byte for byte as they were.
H="$T/dev"
IM="$H/Library/Input Methods"
stub "$IM/$APP" ship
stub "$IM/.autokey-previous" ship-old
SNAP() { (cd "$IM" && find "$APP" .autokey-previous -type f -exec shasum -a 256 {} + | sort); }
before=$(SNAP)
stub "$T/dev1/$DEV" dev1 "$SHIPPING_ID.dev"
stub "$T/dev2/$DEV" dev2 "$SHIPPING_ID.dev"
run "$H" "$T/dev1/$DEV" >/dev/null
[ "$(marker "$IM/$DEV")" = dev1 ] || fail "the development build was not installed as $DEV"
[ ! -e "$IM/.autokey-dev-previous" ] || fail "a fresh development install kept a previous version"
run "$H" "$T/dev2/$DEV" >/dev/null
[ "$(marker "$IM/$DEV")" = dev2 ] || fail "the development reinstall did not replace $DEV"
[ "$(marker "$IM/.autokey-dev-previous")" = dev1 ] || fail "the development reinstall did not keep .autokey-dev-previous"
[ "$(SNAP)" = "$before" ] || fail "installing a development build changed the shipping copy or its previous version"
no_staging "$H" || fail "the development install left a staging directory"
no_calls "development install next to the shipping copy"

# 10. The shipping build still goes to autokey.app, with a development copy installed: the
#     development copy and its previous version are untouched.
dsnap() { (cd "$IM" && find "$DEV" .autokey-dev-previous -type f -exec shasum -a 256 {} + | sort); }
before=$(dsnap)
run "$H" "$T/v2/$APP" >/dev/null
[ "$(marker "$IM/$APP")" = v2 ] || fail "the shipping build was not installed as $APP"
[ "$(marker "$IM/.autokey-previous")" = ship ] || fail "the shipping install did not keep its previous version"
[ "$(dsnap)" = "$before" ] || fail "installing the shipping build changed the development copy"
no_calls "shipping install next to the development copy"

# 11. Any other bundle ID is refused before anything is created.
H="$T/other"
mkdir "$H"
stub "$T/other-src/$APP" other io.github.1cscar.inputmethod.autokey.selftest
if err=$(run "$H" "$T/other-src/$APP" 2>&1 >/dev/null); then fail "a build with another bundle ID was installed"; fi
grep -q "only $SHIPPING_ID and $SHIPPING_ID.dev are installed" <<<"$err" || fail "the refusal did not come from the ID check: $err"
[ -z "$(ls -A "$H")" ] || fail "the refused install created files"
no_calls "other bundle ID"

# 12. Outside files-only mode, a bundle whose signature does not match its files is refused before anything is created: one changed
#     after signing, and an unsigned one. The HOME is temporary and read-only, so a regressed check would still be stopped by the HOME
#     check, never reach the system.
chmod 700 "$T/ro"; rm -rf "$T/ro"; mkdir "$T/ro"; chmod 500 "$T/ro"
stub "$T/changed/$APP" changed
rm "$T/changed/$APP/Contents/marker"   # codesign refuses a loose file in Contents
mkdir "$T/changed/$APP/Contents/Resources"
echo a > "$T/changed/$APP/Contents/Resources/data"
codesign --sign - "$T/changed/$APP"
if err=$(run "$T/ro" "$T/changed/$APP" "" 2>&1 >/dev/null); then fail "ran on a temporary HOME without the hook"; fi
grep -q "HOME is not this account's home directory" <<<"$err" || fail "a whole ad-hoc bundle did not pass the signature check: $err"
echo b > "$T/changed/$APP/Contents/Resources/data"
stub "$T/unsigned/$APP" unsigned
for src in "$T/changed/$APP" "$T/unsigned/$APP"; do
  if err=$(run "$T/ro" "$src" "" 2>&1 >/dev/null); then fail "installed a bundle whose signature does not match: $src"; fi
  grep -q "is damaged: its signature does not match its files" <<<"$err" || fail "the refusal did not come from the signature check: $err"
  [ -z "$(ls -A "$T/ro")" ] || fail "the refused install created files"
done
no_calls "damaged bundles"

# 13. docs/spec/install-and-update.md §5.3: with a copy in /Library (the stand-in), the shipping ID is not installed into the
#     account; the error prints the fully quoted removal command and nothing is created. The development ID still installs.
stub "$SYS/$APP" system
H="$T/guarded"
mkdir "$H"
if err=$(run "$H" "$T/v2/$APP" 2>&1 >/dev/null); then fail "installed into the account while /Library holds a copy"; fi
grep -qF "  sudo rm -rf \"$SYS/$APP\" \"$SYS/.autokey-previous\"" <<<"$err" || fail "the refusal did not print the removal command: $err"
[ -z "$(ls -A "$H")" ] || fail "the refused install created files"
[ "$(marker "$SYS/$APP")" = system ] || fail "the refused install changed the /Library copy"
stub "$T/dev3/$DEV" dev3 "$SHIPPING_ID.dev"
run "$H" "$T/dev3/$DEV" >/dev/null
[ "$(marker "$H/Library/Input Methods/$DEV")" = dev3 ] || fail "the guard stopped a development build"
no_calls "shipping ID with a copy in /Library"

# 14. The installer's user stage (SHANJIE_INSTALL_NO_COPY=1, docs/spec/install-and-update.md §5.7): nothing is copied; this account's copy becomes
#     .autokey-previous (replacing an older one), the /Library copy is untouched.
H="$T/nocopy"
IM="$H/Library/Input Methods"
stub "$IM/$APP" account
stub "$IM/.autokey-previous" older
snap() { (cd "$SYS" && find "$APP" -type f -exec shasum -a 256 {} + | sort); }
before=$(snap)
out=$(SHANJIE_INSTALL_NO_COPY=1 run "$H" "$SYS/$APP")
grep -q '^files only: moved this account' <<<"$out" || fail "the no-copy mode did not end at its files-only line: $out"
[ "$(marker "$IM/.autokey-previous")" = account ] || fail "the no-copy mode did not keep the account copy as .autokey-previous"
[ ! -e "$IM/$APP" ] || fail "the no-copy mode left an account copy: $(ls -A "$IM")"
[ "$(ls -A "$IM")" = .autokey-previous ] || fail "unexpected files: $(ls -A "$IM")"
[ "$(snap)" = "$before" ] || fail "the no-copy mode changed the /Library copy"
no_calls "no-copy mode"
#     Nothing in the account: nothing to do, no error.
H="$T/nocopy-empty"
mkdir "$H"
SHANJIE_INSTALL_NO_COPY=1 run "$H" "$SYS/$APP" >/dev/null
[ -z "$(ls -A "$H/Library/Input Methods")" ] || fail "the no-copy mode created files in an empty account"
#     Any other argument, or the development ID, is refused before anything changes.
H="$T/nocopy-bad"
IM="$H/Library/Input Methods"
stub "$IM/$APP" account
for src in "$T/v2/$APP" "$T/dev3/$DEV"; do
  if err=$(SHANJIE_INSTALL_NO_COPY=1 run "$H" "$src" 2>&1 >/dev/null); then fail "the no-copy mode accepted $src"; fi
  grep -q "SHANJIE_INSTALL_NO_COPY=1 takes only" <<<"$err" || fail "refused for another reason: $err"
done
[ "$(marker "$IM/$APP")" = account ] && [ ! -e "$IM/.autokey-previous" ] || fail "a refused no-copy run changed the account"
no_calls "no-copy refusals"

echo "install-ime.sh file handling: ok"
