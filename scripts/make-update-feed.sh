#!/bin/bash
# Write the signed feed autokey 更新.app reads (docs/spec/macos-autokey.md §2): one item, the newest version. The zip is signed too.
#
#   scripts/make-update-feed.sh <autokey-X.Y.Z-macos.zip> <download URL> <notes.txt> <feed.xml> [private key file]
#
# Without a key file the key comes from this account's keychain (account "autokey"; macOS may ask), and the result is checked against
# macos/update-key.pub. With one it is the drill's throwaway key. The private key is never printed or written.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "error: $*" >&2; exit 1; }
[ "$#" -ge 4 ] && [ "$#" -le 5 ] || fail "usage: $0 <zip> <download URL> <notes.txt> <feed.xml> [private key file]"
ZIP="$1" URL="$2" NOTES="$3" FEED="$4" KEY_FILE="${5:-}"
SIGN="$ROOT/macos/.build/artifacts/sparkle/Sparkle/bin/sign_update"
[ -x "$SIGN" ] || fail "Sparkle's tools are missing; run make bundle first"
[ -f "$ZIP" ] && [ -s "$NOTES" ] || fail "the zip or the notes are missing"
VERSION="$(basename "$ZIP" | sed -n 's/^autokey-\([0-9]*\.[0-9]*\.[0-9]*\)-macos\.zip$/\1/p')"
[ -n "$VERSION" ] || fail "the zip must be named autokey-X.Y.Z-macos.zip"
KEY=(--account autokey)
if [ -n "$KEY_FILE" ]; then
  KEY=(--ed-key-file "$KEY_FILE")
else
  KEYS="$(dirname "$SIGN")/generate_keys"
  [ "$("$KEYS" --account autokey -p)" = "$(cat "$ROOT/macos/update-key.pub")" ] || fail "the keychain's key is not macos/update-key.pub"
  [ "$URL" = "https://github.com/1cscar/autokey/releases/download/mac-$VERSION/$(basename "$ZIP")" ] || fail "not the release's download URL: $URL"
fi

SIGNATURE="$("$SIGN" "${KEY[@]}" -p "$ZIP")"
[[ "$SIGNATURE" =~ ^[A-Za-z0-9+/]{86}==$ ]] || fail "no signature"
python3 -I - "$VERSION" "$URL" "$NOTES" "$FEED" "$SIGNATURE" "$(stat -f %z "$ZIP")" <<'PY'
import sys
from email.utils import formatdate
from xml.sax.saxutils import escape, quoteattr
version, url, notes, feed, signature, length = sys.argv[1:]
text = open(notes, encoding="utf-8").read().strip()
open(feed, "w", encoding="utf-8").write(f"""<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>autokey</title>
    <item>
      <title>{version}</title>
      <pubDate>{formatdate(usegmt=True)}</pubDate>
      <sparkle:version>{version}</sparkle:version>
      <sparkle:shortVersionString>{version}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
      <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
      <description sparkle:format="plain-text">{escape(text)}</description>
      <enclosure url={quoteattr(url)} length="{length}" type="application/octet-stream" sparkle:edSignature="{signature}"/>
    </item>
  </channel>
</rss>
""")
PY
"$SIGN" "${KEY[@]}" "$FEED" >/dev/null
"$SIGN" "${KEY[@]}" --verify "$FEED" >/dev/null || fail "the feed's signature does not verify"
"$SIGN" "${KEY[@]}" --verify "$ZIP" "$SIGNATURE" >/dev/null || fail "the zip's signature does not verify"
xmllint --noout "$FEED"
echo "wrote $FEED ($VERSION)"
