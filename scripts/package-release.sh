#!/bin/bash
# Build everything a Mac release publishes, into build/release/ (docs/spec/macos-autokey.md §2). Publishes nothing.
#
#   scripts/package-release.sh X.Y.Z
#
#   autokey-mac-X.Y.Z-installer.zip   安裝 autokey.app, for a first install
#   autokey-X.Y.Z-macos.zip           the same input method, byte for byte the zip inside the installer, for autokey 更新.app
#   SHA256SUMS-mac.txt
#   updates.xml                       the signed feed; copied to macos/updates.xml only after the release is public
#
# The notes shown before an update: docs/releases/mac-X.Y.Z.txt (plain text).
set -euo pipefail

cd "$(dirname "$0")/.."
fail() { echo "error: $*" >&2; exit 1; }
[ "$#" -eq 1 ] && [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "usage: $0 X.Y.Z"
V="$1" ID=io.github.1cscar.inputmethod.autokey OUT=build/release
NOTES="docs/releases/mac-$V.txt"
[ -s "$NOTES" ] || fail "$NOTES is missing"
[ -z "$(git status --porcelain)" ] || fail "commit first: a release is built from a commit"
[ ! -e "$OUT" ] || fail "$OUT exists; move it away first"

SHANJIE_VERSION="$V" BUNDLE_ID="$ID" AUTOKEY_UPDATES=1 make bundle
UPDATES=1 SKIP_RUN=1 EXPECTED_BUNDLE_ID="$ID" scripts/check-app.sh build/autokey.app
scripts/test-sandbox-mutations.sh build/autokey.app
make installer
scripts/check-installer.sh
mkdir -p "$OUT"
cp "build/autokey-$V-macos.zip" "$OUT/"
ditto -c -k --keepParent "build/安裝 autokey.app" "$OUT/autokey-mac-$V-installer.zip"
scripts/make-update-feed.sh "$OUT/autokey-$V-macos.zip" \
  "https://github.com/1cscar/autokey/releases/download/mac-$V/autokey-$V-macos.zip" "$NOTES" "$OUT/updates.xml"
(cd "$OUT" && shasum -a 256 "autokey-mac-$V-installer.zip" "autokey-$V-macos.zip" > SHA256SUMS-mac.txt && cat SHA256SUMS-mac.txt)
