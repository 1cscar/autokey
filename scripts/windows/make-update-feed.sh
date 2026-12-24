#!/bin/bash
# Write the signed manifest the Windows version reads (docs/spec/windows-tip.md §7): the newest version and its installer's SHA-256.
#
#   scripts/windows/make-update-feed.sh <autokey-X.Y.Z-x64-setup.exe> <updates.txt>
#
# Runs on the Mac whose keychain holds the update key (account "autokey"; macOS may ask). The private key is never printed or written.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
fail() { echo "error: $*" >&2; exit 1; }
[ "$#" -eq 2 ] || fail "usage: $0 <setup.exe> <updates.txt>"
# Before anything is signed: the check at the end needs it.
command -v cargo > /dev/null || fail "cargo is not in PATH. Nothing was signed or changed. Add Rust to PATH, for example: export PATH=\"\$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:\$PATH\""
SETUP="$1" FEED="$2"
BIN="$ROOT/macos/.build/artifacts/sparkle/Sparkle/bin"
[ -x "$BIN/sign_update" ] || fail "Sparkle's tools are missing; run make bundle first"
[ -f "$SETUP" ] || fail "no such installer: $SETUP"
VERSION="$(basename "$SETUP" | sed -nE 's/^autokey-((0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))-x64-setup\.exe$/\1/p')"
[ -n "$VERSION" ] || fail "the installer must be named autokey-X.Y.Z-x64-setup.exe"
[ "$("$BIN/generate_keys" --account autokey -p)" = "$(cat "$ROOT/macos/update-key.pub")" ] || fail "the keychain's key is not macos/update-key.pub"

SHA="$(shasum -a 256 "$SETUP" | cut -d ' ' -f 1)"
# The new list is made beside the old one, which stays as it is until the check has passed.
DIR="$(cd "$(dirname "$FEED")" && pwd)"
BODY="$(mktemp)" NEW="$(mktemp "$DIR/.updates.XXXXXX")" LOG="$(mktemp)"
trap 'rm -f "$BODY" "$NEW" "$LOG"' EXIT
printf 'format=shanjie-windows-update-v1\nversion=%s\nsha256_x64=%s\n' "$VERSION" "$SHA" > "$BODY"
SIGNATURE="$("$BIN/sign_update" --account autokey -p "$BODY")" || fail "sign_update failed; $FEED is as it was"
[[ "$SIGNATURE" =~ ^[A-Za-z0-9+/]{86}==$ ]] || fail "no signature; $FEED is as it was"
{ cat "$BODY"; printf 'ed25519=%s\n' "$SIGNATURE"; } > "$NEW"

# The client's own check of it, with the public key it ships. Building it and what it says are two different things.
check() {
  SHANJIE_FEED_MANIFEST="$NEW" SHANJIE_FEED_VERSION="$VERSION" SHANJIE_FEED_SHA256_X64="$SHA" \
    cargo test --quiet --locked --manifest-path "$ROOT/windows/settings/Cargo.toml" --lib "$@" > "$LOG" 2>&1
}
check --no-run || { cat "$LOG" >&2; fail "the check could not be built, so nothing is known about the signature; $FEED is as it was"; }
if ! check -- --ignored --exact updater::tests::release_feed_manifest_verifies_with_the_production_key; then
  cat "$LOG" >&2
  grep -q 'test result: FAILED' "$LOG" || fail "the check could not be run, so nothing is known about the signature; $FEED is as it was"
  fail "the client refuses the signed list; $FEED is as it was"
fi
grep -q '1 passed' "$LOG" || { cat "$LOG" >&2; fail "the check was not found, so nothing is known about the signature; $FEED is as it was"; }
chmod 644 "$NEW"
mv -f "$NEW" "$FEED"
echo "wrote $FEED ($VERSION)"
