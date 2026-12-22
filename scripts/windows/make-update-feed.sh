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
SETUP="$1" FEED="$2"
BIN="$ROOT/macos/.build/artifacts/sparkle/Sparkle/bin"
[ -x "$BIN/sign_update" ] || fail "Sparkle's tools are missing; run make bundle first"
[ -f "$SETUP" ] || fail "no such installer: $SETUP"
VERSION="$(basename "$SETUP" | sed -nE 's/^autokey-((0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))-x64-setup\.exe$/\1/p')"
[ -n "$VERSION" ] || fail "the installer must be named autokey-X.Y.Z-x64-setup.exe"
[ "$("$BIN/generate_keys" --account autokey -p)" = "$(cat "$ROOT/macos/update-key.pub")" ] || fail "the keychain's key is not macos/update-key.pub"

SHA="$(shasum -a 256 "$SETUP" | cut -d ' ' -f 1)"
BODY="$(mktemp)"
trap 'rm -f "$BODY"' EXIT
printf 'format=shanjie-windows-update-v1\nversion=%s\nsha256_x64=%s\n' "$VERSION" "$SHA" > "$BODY"
SIGNATURE="$("$BIN/sign_update" --account autokey -p "$BODY")"
[[ "$SIGNATURE" =~ ^[A-Za-z0-9+/]{86}==$ ]] || fail "no signature"
{ cat "$BODY"; printf 'ed25519=%s\n' "$SIGNATURE"; } > "$FEED"

# The client's own check of it, with the public key it ships.
SHANJIE_FEED_MANIFEST="$(cd "$(dirname "$FEED")" && pwd)/$(basename "$FEED")" SHANJIE_FEED_VERSION="$VERSION" SHANJIE_FEED_SHA256_X64="$SHA" \
  cargo test --quiet --locked --manifest-path "$ROOT/windows/settings/Cargo.toml" --lib -- \
  --ignored --exact updater::tests::release_feed_manifest_verifies_with_the_production_key | grep -q '1 passed' || { rm -f "$FEED"; fail "the client refuses the manifest"; }
echo "wrote $FEED ($VERSION)"
