#!/bin/bash
# Install autokey.app as the current user's input method (docs/spec/install-and-update.md).
# Run by the user. Agents and CI only run it through scripts/test-install-ime.sh, with HOME
# on a temporary directory, a stub app and SHANJIE_INSTALL_FILES_ONLY=1. No sudo: it writes only to
# the user's ~/Library/Input Methods. Do not run two installs at the same time.
#
#   scripts/install-ime.sh <path to autokey.app or autokey-dev.app>
#
# The argument is usually the unzipped release asset; a local build works too. The destination
# follows the bundle's CFBundleIdentifier (docs/spec/install-and-update.md §2.1, §2.6, §6.1):
#   io.github.1cscar.inputmethod.autokey      autokey.app, previous kept as .autokey-previous
#   io.github.1cscar.inputmethod.autokey.dev  autokey-dev.app (the default local build), previous kept as
#                                             .autokey-dev-previous; never touches the shipping copy
#   anything else                        refused
#
# docs/spec/install-and-update.md: the installer can also put the shipping ID into /Library/Input Methods ("This Mac").
# This script never installs there. It refuses to put the shipping ID into ~/Library while /Library holds a copy (one copy
# of the shipping ID per Mac), printing the removal command. With SHANJIE_INSTALL_NO_COPY=1 and the argument
# "/Library/Input Methods/autokey.app" it copies nothing: the installer's user stage after its root stage (docs/spec/install-and-update.md §5.7)
# moves this account's copy to .autokey-previous, runs lsregister -f on the /Library copy and stops this
# account's old processes in both locations; registration is the installer's.
#
# autokey has no Developer ID, so the signature only proves the bundle is whole (nothing missing or changed since it was built), not
# who built it.
set -euo pipefail

fail() { echo "error: $*" >&2; exit 1; }
ENABLE_HELPER="Contents/Helpers/autokey"
has_enable_helper() { [ -f "$1/$ENABLE_HELPER" ] && [ ! -L "$1/$ENABLE_HELPER" ] && [ -x "$1/$ENABLE_HELPER" ]; }
print_enable_command_for() {
  if has_enable_helper "$1"; then
    echo "  ~/Library/Input\\ Methods/$NAME.app/$ENABLE_HELPER" >&2
  else
    echo "  ~/Library/Input\\ Methods/$NAME.app/Contents/MacOS/autokey install" >&2
  fi
}
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

[ -n "${HOME:-}" ] || fail "HOME is empty"
[ "$(id -u)" -ne 0 ] || fail "do not run this with sudo or as root"
[ "$#" -eq 1 ] || fail "usage: $0 <path to autokey.app or autokey-dev.app>"
SRC="$1"
[ -d "$SRC" ] && [ -x "$SRC/Contents/MacOS/autokey" ] || fail "$SRC is not an input method bundle (Contents/MacOS/autokey is missing)"
SHIPPING_ID=io.github.1cscar.inputmethod.autokey
ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$SRC/Contents/Info.plist" 2>/dev/null || true)"
IM="$HOME/Library/Input Methods"
case "$ID" in
  "$SHIPPING_ID")     NAME=autokey PREV="$IM/.autokey-previous" ;;
  "$SHIPPING_ID.dev") NAME=autokey-dev PREV="$IM/.autokey-dev-previous" ;;
  *) fail "$SRC has bundle ID '$ID'; only $SHIPPING_ID and $SHIPPING_ID.dev are installed" ;;
esac
DEST="$IM/$NAME.app"
SYSTEM_IM="/Library/Input Methods"
NO_COPY="${SHANJIE_INSTALL_NO_COPY:-}"
# Before anything else touches the system. Files-only mode (the tests) installs stubs that are not signed.
if [ "${SHANJIE_INSTALL_FILES_ONLY:-}" != 1 ]; then
  codesign --verify --strict --deep "$SRC" || fail "$SRC is damaged: its signature does not match its files"
fi

# Only a real install may touch the system (LaunchServices, running processes, the input source
# registry). With HOME pointed anywhere other than this account's home directory, as the tests do,
# the script refuses unless SHANJIE_INSTALL_FILES_ONLY=1, which stops before any of that. A stray
# registration of an unsigned bundle makes macOS show "is damaged" dialogs on the
# user's screen (seen when a review agent ran a copied binary inside such a bundle).
FILES_ONLY="${SHANJIE_INSTALL_FILES_ONLY:-}"
ACCOUNT_HOME="$(dscl . -read "/Users/$(id -un)" NFSHomeDirectory 2>/dev/null | awk '{print $2}')"
if [ "$FILES_ONLY" != 1 ]; then
  [ -n "$ACCOUNT_HOME" ] && [ "$(cd "$HOME" && pwd -P)" = "$(cd "$ACCOUNT_HOME" && pwd -P)" ] \
    || fail "HOME is not this account's home directory; refusing to install (tests set SHANJIE_INSTALL_FILES_ONLY=1)"
else
  # Tests point this at a stand-in that only records calls, as a tripwire: files-only mode must
  # never call lsregister. Ignored outside files-only mode.
  LSREGISTER="${SHANJIE_TEST_LSREGISTER:-$LSREGISTER}"
  # A stand-in for /Library/Input Methods (tests only; ignored outside files-only mode).
  SYSTEM_IM="${SHANJIE_TEST_SYSTEM_IM:-$SYSTEM_IM}"
fi
unregister() { [ "$FILES_ONLY" = 1 ] || "$LSREGISTER" -u "$1" 2>/dev/null || true; }

if [ "$NO_COPY" = 1 ]; then
  [ "$ID" = "$SHIPPING_ID" ] && [ "$SRC" = "$SYSTEM_IM/autokey.app" ] \
    || fail "SHANJIE_INSTALL_NO_COPY=1 takes only $SYSTEM_IM/autokey.app (the installer's user stage)"
elif [ "$ID" = "$SHIPPING_ID" ] && { [ -e "$SYSTEM_IM/autokey.app" ] || [ -L "$SYSTEM_IM/autokey.app" ]; }; then
  # docs/spec/install-and-update.md §5.3: one copy of the shipping ID per Mac. Nothing is changed.
  echo "error: autokey is already installed for this Mac in $SYSTEM_IM, so it is not installed into your account too." >&2
  echo "To install it for your account only, remove this Mac's copy first (an administrator password is needed), then run this again:" >&2
  echo "  sudo rm -rf \"$SYSTEM_IM/autokey.app\" \"$SYSTEM_IM/.autokey-previous\"" >&2
  exit 1
fi

# The only paths this script removes or moves, all inside ~/Library/Input Methods: the installed
# bundle (DEST), staging directories and the kept previous version
# (PREV). The helper directory names do not end in .app (the staging directory does contain a
# $NAME.app while the copy runs).
mkdir -p "$IM"
# A run killed outright (SIGKILL, power loss) can leave a .autokey-staging-* behind; it is not
# removed automatically, because a concurrent run's live staging directory looks the same.

# 1. Copy the new bundle to a fresh staging directory next to the destination. A failed copy
#    leaves the installed bundle untouched.
STAGE=
[ "$NO_COPY" = 1 ] || STAGE="$(mktemp -d "$IM/.autokey-staging-XXXXXX")"
MOVED=
KEPT=
cleanup() {
  # Only if the script stops after the old bundle was actually moved aside (MOVED, set once that
  # mv succeeded) but before the new one moved in: put the new one in place, so the user is not
  # left without an installed copy. Never on a failed copy, where the staged bundle may be
  # incomplete.
  if [ -n "$STAGE" ] && [ -n "$MOVED" ] && [ ! -e "$DEST" ] && [ -d "$STAGE/$NAME.app" ]; then
    mv "$STAGE/$NAME.app" "$DEST" || true
    # Not "rerun the script": that would keep this version as the previous one and drop the real one.
    echo "interrupted: the new version is in place but not registered. Run:" >&2
    echo "  $LSREGISTER -f ~/Library/Input\\ Methods/$NAME.app" >&2
    print_enable_command_for "$DEST"
  fi
  [ -z "$STAGE" ] || rm -rf "$STAGE"
}
trap cleanup EXIT
[ "$NO_COPY" = 1 ] || ditto "$SRC" "$STAGE/$NAME.app"

# 2. Put the new bundle in place and keep the previous version as PREV (replacing an older one kept
#    there). The two change places in one step (the new bundle's helper does it): an input method
#    missing even for a moment is dropped from the system's input menu until the next restart
#    (docs/spec/macos-autokey.md §7). Without the helper, or if the exchange fails, the old one is
#    moved aside first.
OLD=
SWAPPED=
if [ -e "$DEST" ]; then OLD="$DEST"; fi
if [ -n "$OLD" ]; then
  if [ -e "$PREV" ]; then
    chmod -R u+w "$PREV"   # a read-only directory must not block upgrades
    rm -rf "$PREV"
  fi
  if [ "$NO_COPY" = 1 ]; then
    # The user stage (docs/spec/install-and-update.md §5.7): unregistered where it is, then moved;
    # the /Library copy is already in place and is registered below.
    unregister "$OLD"
    mv "$OLD" "$PREV"
  else
    if has_enable_helper "$STAGE/$NAME.app" && "$STAGE/$NAME.app/$ENABLE_HELPER" --swap "$STAGE/$NAME.app" "$DEST"; then
      mv "$STAGE/$NAME.app" "$PREV"
      SWAPPED=1
    else
      echo "warning: replaced in two steps; if $NAME is missing from the input menu, restart the Mac" >&2
      mv "$OLD" "$PREV"
      MOVED=1
    fi
  fi
  KEPT=1
fi
[ "$NO_COPY" = 1 ] || [ -n "$SWAPPED" ] || mv "$STAGE/$NAME.app" "$DEST"
MOVED=
[ "$KEPT" = 1 ] && echo "previous version kept at ~/Library/Input Methods/$(basename "$PREV")"
# Test hook (scripts/test-install-ime.sh): stop after the file swap, before touching running
# processes or the input source registry.
if [ "$FILES_ONLY" = 1 ]; then
  if [ "$NO_COPY" = 1 ]; then echo "files only: moved this account's copy aside for $SRC"; else echo "files only: installed to $DEST"; fi
  exit 0
fi

# 3. Register the new bundle with LaunchServices (after the test hook: tests must not register
#    anything), then stop the running old copy, matched by its full path (regex characters in HOME
#    escaped): only this ID's own folder,
#    so installing a development build never stops the shipping copy. None running is fine.
REGISTERED="$DEST"
[ "$NO_COPY" = 1 ] && REGISTERED="$SRC"
"$LSREGISTER" -f "$REGISTERED" 2>/dev/null \
  || echo "warning: lsregister -f failed; log out and back in if the old version keeps running" >&2
REAL_HOME="$(cd "$HOME" && pwd -P)"
esc() { printf '%s' "$1" | sed 's/[][\.*^$+?(){}|]/\\&/g'; }
LOCATIONS="$(esc "$REAL_HOME/Library/Input Methods/")"
# The shipping ID may also run from /Library (docs/spec/install-and-update.md §5.7); -U keeps it to this account.
[ "$ID" = "$SHIPPING_ID" ] && LOCATIONS="($LOCATIONS|$(esc "$SYSTEM_IM/"))"
PATTERN="^$LOCATIONS$NAME\\.app/Contents/MacOS/autokey( |\$)"
ME="$(id -u)"
rc=0
pkill -U "$ME" -f "$PATTERN" || rc=$?
[ "$rc" -eq 0 ] || [ "$rc" -eq 1 ] || fail "pkill failed ($rc)"
# Wait for it to exit, so the new process can take over the input method's connection name.
for _ in 1 2 3 4 5 6 7 8 9 10; do pgrep -U "$ME" -f "$PATTERN" >/dev/null || break; sleep 0.5; done
pgrep -U "$ME" -f "$PATTERN" >/dev/null \
  && echo "warning: an autokey process is still running after 5 s; if the old version keeps serving input, log out and back in" >&2

# The installer app (docs/spec/install-and-update.md §6.1) registers and enables in its own
# process, so it stops here, after the file swap, lsregister -f and stopping the old process.
# Files-only mode exits earlier, before step 3, so it takes precedence.
if [ "${SHANJIE_INSTALL_SKIP_REGISTER:-}" = 1 ] || [ "$NO_COPY" = 1 ]; then
  echo "files and processes done; registration skipped"
  exit 0
fi

# 4. Register, enable the input mode and disable the old two modes, from the installed copy. The
#    exit code is kept, not swallowed: 3 means the system has not accepted the input method yet
#    (add it in System Settings > Keyboard > Input Sources) or has not loaded the new input mode
#    list. docs/spec/install-and-update.md §5.8: `install` registers only when the system does not know the
#    mode yet, so an update of an enabled copy changes nothing and prints "registration skipped".
rc=0
if has_enable_helper "$DEST"; then
  trap ':' INT
  "$DEST/$ENABLE_HELPER" || rc=$?
  trap - INT
else
  "$DEST/Contents/MacOS/autokey" install || rc=$?
fi
if [ "$rc" -eq 3 ] || [ "$rc" -eq 130 ]; then
  # Not accepted yet is fixed in System Settings, not by running anything again; rerunning the
  # whole script would keep the version just installed as the previous one and delete the real
  # previous version.
  echo "系統還沒接受新的輸入法：請到「系統設定 → 鍵盤」，在「輸入方式」按「編輯⋯」和「+」，選「繁體中文」裡的「${NAME}」，按「加入」。" >&2
  exit 3
fi
if [ "$rc" -ne 0 ]; then
  echo "error: registering the input method failed." >&2
  # Checked on disk, not by KEPT: an earlier run killed between the two renames also leaves one.
  if [ -d "$PREV" ]; then
    echo "To go back to the previous version:" >&2
    echo "  rm -rf ~/Library/Input\\ Methods/$NAME.app" >&2
    echo "  mv ~/Library/Input\\ Methods/$(basename "$PREV") ~/Library/Input\\ Methods/$NAME.app" >&2
    echo "  $LSREGISTER -f ~/Library/Input\\ Methods/$NAME.app" >&2
    echo "  pkill -f '$PATTERN'" >&2
    print_enable_command_for "$PREV"
  fi
  exit 1
fi

echo
echo "Next: choose $NAME from the input menu in the menu bar. If it is missing there, go to System Settings > Keyboard >"
echo "Input Sources > Edit… > +, choose $NAME under 繁體中文 and press 加入."
