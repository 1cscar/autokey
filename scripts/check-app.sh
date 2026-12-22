#!/bin/bash
# Acceptance checks 2, 3 and 6 of docs/spec/macos-shell.md §11 on a built app (CI runs this
# after scripts/build-app.sh). Read-only towards the system: the input source list is only read
# (TISCreateInputSourceList), never registered or enabled, and the app is never launched as an
# input method: it runs only with `--selftest` and with arguments it must refuse.
#
# The bundle is sandboxed, so check 6 creates the bundle ID's container on its first run; outside CI it therefore refuses the
# shipping ID. SKIP_RUN=1 runs checks 2 and 3 only and never executes the bundle.
#
#   [EXPECTED_BUNDLE_ID=<id>] [SKIP_RUN=1] scripts/check-app.sh [app]
#
# EXPECTED_BUNDLE_ID defaults to the shipping ID; the folder and names follow from it (the table in docs/spec/install-and-update.md
# §2.1, the same as scripts/build-app.sh). The app defaults to build/<folder>.
#
# Only autokey 更新.app connects (docs/spec/macos-autokey.md §2): Sparkle is there and nowhere else, the input method has no network
# entitlement, and its Info.plist has either no update key at all or exactly the published ones. UPDATES=1 requires them (a release);
# UPDATE_TEST_FEED and UPDATE_TEST_KEY name the drill's. No executable carries the upstream project's identity or update source.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "error: $*" >&2; exit 1; }
SHIPPING_ID=io.github.1cscar.inputmethod.autokey
ID="${EXPECTED_BUNDLE_ID:-$SHIPPING_ID}"
if [ "$ID" = "$SHIPPING_ID" ]; then
  NAME_ZH=autokey NAME_EN=autokey
else
  NAME_ZH=autokey-dev NAME_EN="autokey-dev"
fi
APP="${1:-$ROOT/build/$NAME_ZH.app}"
BIN="$APP/Contents/MacOS/autokey"
PLIST="$APP/Contents/Info.plist"
pb() { /usr/libexec/PlistBuddy -c "Print :$1" "${2:-$PLIST}" 2>/dev/null; }
MODE="$ID.zhuyin"

# --- 2: Info.plist and Resources (one input mode, the folder and the zh-Hant / en names; with
# docs/spec/install-and-update.md §2.1: the migration list only for the shipping ID)
[ "$(basename "$APP")" = "$NAME_ZH.app" ] || fail "the bundle folder is not $NAME_ZH.app"
plutil -lint "$PLIST" >/dev/null || fail "Info.plist does not lint"
[ "$(pb CFBundleDevelopmentRegion)" = en ] || fail "CFBundleDevelopmentRegion"
[ "$(pb CFBundleName)" = "$NAME_EN" ] || fail "CFBundleName"
[ "$(pb CFBundleDisplayName)" = "$NAME_ZH" ] || fail "CFBundleDisplayName must equal the folder name"
[ "$(pb LSHasLocalizedDisplayName)" = true ] || fail "LSHasLocalizedDisplayName"
[ "$(pb CFBundleIdentifier)" = "$ID" ] || fail "bundle ID is not $ID"
[ "$(pb InputMethodConnectionName)" = "${ID}_Connection" ] || fail "InputMethodConnectionName"
[ ! -e "$APP/Contents/Resources/container-migration.plist" ] || fail "the bundle carries container-migration.plist (it would move another program's data)"
[ "$(pb InputMethodServerControllerClass)" = ShanjieInputController ] || fail "InputMethodServerControllerClass"
[ "$(pb InputMethodServerDelegateClass)" = ShanjieInputController ] || fail "InputMethodServerDelegateClass"
[ "$(pb LSUIElement)" = true ] || fail "LSUIElement"
# Exactly one input mode: its entries are the only lines indented by one level.
[ "$(pb ComponentInputModeDict:tsInputModeListKey | grep -E '^    [^ }]' | sed 's/ = .*//')" = "    $MODE" ] \
  || fail "the input mode list is not exactly $MODE"
K="ComponentInputModeDict:tsInputModeListKey:$MODE"
[ "$(pb "$K:TISIntendedLanguage")" = zh-Hant ] || fail "mode: TISIntendedLanguage"
[ "$(pb "$K:tsInputModeScriptKey")" = smTradChinese ] || fail "mode: tsInputModeScriptKey"
[ "$(pb ComponentInputModeDict:tsVisibleInputModeOrderedArrayKey)" = "$(printf 'Array {\n    %s\n}' "$MODE")" ] || fail "visible mode list"
R="$APP/Contents/Resources"
for lp in "zh-Hant|$NAME_ZH" "en|$NAME_EN"; do
  IFS='|' read -r l name <<<"$lp"
  S="$R/$l.lproj/InfoPlist.strings"
  plutil -lint "$S" >/dev/null || fail "$l InfoPlist.strings does not lint"
  for k in CFBundleName CFBundleDisplayName "$MODE"; do
    [ "$(pb "$k" "$S")" = "$name" ] || fail "$l InfoPlist.strings: $k"
  done
done
for f in mcbpmf-data.txt overlay-add.tsv sandhi-add.tsv names-add.tsv lexicon-core.sjlx predidx-core.sjpi bigram.sjli demote.tsv variant-order.tsv std-exempt.tsv rerank-protect.tsv word-boost.tsv digits.tsv mixed-words.tsv english.tsv chewing-symbols.dat models.tsv autokey.tiff \
         packs/acg-add.tsv packs/acg-sources.tsv packs/acg.json packs/it-add.tsv packs/it-sources.tsv packs/it.json packs/beauty-add.tsv packs/beauty-sources.tsv packs/beauty.json packs/meme-add.tsv packs/meme-sources.tsv packs/meme.json packs/medical-add.tsv packs/medical-boost.tsv packs/medical-protect.tsv packs/medical-sources.tsv packs/medical.json packs/legal-add.tsv packs/legal-boost.tsv packs/legal-protect.tsv packs/legal-sources.tsv packs/legal.json packs/astro-add.tsv packs/astro-boost.tsv packs/astro-protect.tsv packs/astro-sources.tsv packs/astro.json packs/acgmeme-add.tsv packs/acgmeme.json packs/quotes-add.tsv packs/quotes.json LICENSES/LICENSE LICENSES/McBopomofo-MIT.txt LICENSES/data.md LICENSES/CC-BY-SA-4.0-attribution.txt \
         LICENSES/name-suggestion-index-BSD-3-Clause.txt LICENSES/ESDB-Copyright.txt LICENSES/Linguist-MIT.txt LICENSES/Homebrew-BSD-2-Clause.txt LICENSES/GoogleBooksNgram-CC-BY-3.0.txt LICENSES/colloquial-attribution.tsv LICENSES/MOE-dict-revised-terms.txt LICENSES/MOE-dict-concised-terms.txt LICENSES/libchewing-data-CC-BY-4.0.txt; do
  [ -s "$R/$f" ] || fail "Resources/$f is missing or empty"
done
# The models: the bundled models.tsv is the list (docs/spec/models.md §1.3), checked both ways against the files.
"$(dirname "$0")/check-models.sh" bundle "$R" "$ROOT" || exit 1
cmp -s "$R/models.tsv" "$(dirname "$0")/../data/models.tsv" || fail "Resources/models.tsv differs from data/models.tsv"
(cd "$R" && shasum -a 256 -c "$ROOT/data/opencc/SHA256SUMS") || fail "the bundled OpenCC tables are missing or do not match data/opencc/SHA256SUMS"
cmp -s "$R/LICENSES/OpenCC-Apache-2.0.txt" "$ROOT/LICENSES/OpenCC-Apache-2.0.txt" || fail "Resources/LICENSES/OpenCC-Apache-2.0.txt differs from LICENSES/OpenCC-Apache-2.0.txt"
# lexicon-core.sjlx is optional for the core too (without it the engine builds the lexicon from the texts, and nothing says so; docs/spec/lexicon-binary.md
# §7): rebuilt here from the repository's texts by the same evaluation CLI in a fresh folder, it must equal the bundle's byte for byte. data/lexicon holds
# digits.tsv, so the rebuilt file carries the digit table: a bundle whose file was built before its digits.tsv was in place (no table in it) differs here.
cargo build --release --locked -p cli --bin shanjie-eval --manifest-path "$ROOT/Cargo.toml" >/dev/null 2>&1 || fail "cannot build shanjie-eval (cargo build --release --locked -p cli --bin shanjie-eval)"
LEXBIN_TMP="$(mktemp -d)"
trap 'rm -rf "$LEXBIN_TMP"' EXIT
"$ROOT/target/release/shanjie-eval" lexbin build --lexicon "$ROOT/data/lexicon" --out "$LEXBIN_TMP/lexicon-core.sjlx" 2>/dev/null || fail "shanjie-eval lexbin build failed on data/lexicon"
cmp -s "$R/lexicon-core.sjlx" "$LEXBIN_TMP/lexicon-core.sjlx" || fail "Resources/lexicon-core.sjlx differs from the one rebuilt from data/lexicon"
# predidx-core.sjpi likewise (docs/spec/prediction-index-binary.md §5: without it the engine builds the index at run time, and nothing says so). It binds
# the .sjlx and data/lm/bigram.sjlm, so it is rebuilt from a folder of links to data/lexicon (minus the two binaries) plus the .sjlx rebuilt above, and the
# model is first checked against its recorded hash: an index rebuilt from another model would match nothing and say so only as a difference.
(cd "$ROOT" && shasum -a 256 -c data/bigram.sjlm.sha256 >/dev/null 2>&1) || fail "data/lm/bigram.sjlm does not match data/bigram.sjlm.sha256"
PREDIDX_SRC="$LEXBIN_TMP/lexicon"
mkdir "$PREDIDX_SRC"
for f in "$ROOT"/data/lexicon/*; do
  case "$(basename "$f")" in lexicon-core.sjlx|predidx-core.sjpi) ;; *) ln -s "$f" "$PREDIDX_SRC/" ;; esac
done
cp "$LEXBIN_TMP/lexicon-core.sjlx" "$PREDIDX_SRC/"
"$ROOT/target/release/shanjie-eval" predidx build --lexicon "$PREDIDX_SRC" --lm "$ROOT/data/lm/bigram.sjlm" --out "$LEXBIN_TMP/predidx-core.sjpi" 2>/dev/null || fail "shanjie-eval predidx build failed on data/lexicon and data/lm/bigram.sjlm"
cmp -s "$R/predidx-core.sjpi" "$LEXBIN_TMP/predidx-core.sjpi" || fail "Resources/predidx-core.sjpi differs from the one rebuilt from data/lexicon and data/lm/bigram.sjlm"
# bigram.sjli likewise (docs/spec/models.md §2.4: without it the engine builds the model's word offsets and back-off weights on the heap, and nothing says so):
# rebuilt from data/lm/bigram.sjlm (checked against its recorded hash above), it must equal the bundle's byte for byte.
"$ROOT/target/release/shanjie-eval" lmidx build --lm "$ROOT/data/lm/bigram.sjlm" --out "$LEXBIN_TMP/bigram.sjli" 2>/dev/null || fail "shanjie-eval lmidx build failed on data/lm/bigram.sjlm"
cmp -s "$R/bigram.sjli" "$LEXBIN_TMP/bigram.sjli" || fail "Resources/bigram.sjli differs from the one rebuilt from data/lm/bigram.sjlm"
# digits.tsv is optional for the core (a missing table turns the feature off without a word), so the bundle must carry exactly the repo's.
cmp -s "$R/digits.tsv" "$(dirname "$0")/../data/lexicon/digits.tsv" || fail "Resources/digits.tsv differs from data/lexicon/digits.tsv"
# So is mixed-words.tsv (a missing or bad table leaves the mixed words out of the candidate list without a word).
cmp -s "$R/mixed-words.tsv" "$(dirname "$0")/../data/lexicon/mixed-words.tsv" || fail "Resources/mixed-words.tsv differs from data/lexicon/mixed-words.tsv"
# So is word-boost.tsv (docs/spec/decoder.md §4.8: without it the decoder lifts no school abbreviation, and nothing says so).
cmp -s "$R/word-boost.tsv" "$(dirname "$0")/../data/lexicon/word-boost.tsv" || fail "Resources/word-boost.tsv differs from data/lexicon/word-boost.tsv"
grep -q '^word-boost.tsv:' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list word-boost.tsv"
grep -q 'predidx-core.sjpi' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list predidx-core.sjpi"
grep -q '^bigram.sjli:' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list bigram.sjli"
# So is english.tsv (without it the closing-key comparison of docs/spec/english-mixed.md §16 never happens, and nothing says so).
cmp -s "$R/english.tsv" "$(dirname "$0")/../data/lexicon/english.tsv" || fail "Resources/english.tsv differs from data/lexicon/english.tsv"
# So is chewing-symbols.dat (key scheme 2's symbol menu, docs/spec/keys-and-composition.md §4.1.2: without it the menu is empty and nothing says so), with its licence text and attribution.
cmp -s "$R/chewing-symbols.dat" "$(dirname "$0")/../data/lexicon/chewing-symbols.dat" || fail "Resources/chewing-symbols.dat differs from data/lexicon/chewing-symbols.dat"
cmp -s "$R/LICENSES/libchewing-data-CC-BY-4.0.txt" "$ROOT/LICENSES/libchewing-data-CC-BY-4.0.txt" || fail "Resources/LICENSES/libchewing-data-CC-BY-4.0.txt differs from LICENSES/libchewing-data-CC-BY-4.0.txt"
grep -q '^chewing-symbols.dat:' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list chewing-symbols.dat"
# The app icon (docs/spec/macos-shell.md §1.4): compiled by actool, named in Info.plist.
for f in Assets.car AppIcon.icns; do [ -s "$R/$f" ] || fail "Resources/$f (the app icon) is missing or empty"; done
for k in CFBundleIconName CFBundleIconFile; do [ "$(pb "$k")" = AppIcon ] || fail "Info.plist $k is not AppIcon"; done
# The word pack manifests (docs/spec/lexicon-and-packs.md §4.1, §4.2, §7.2): every file one lists is there with the SHA-256 it
# records, and the attribution file names the ACG pack. quotes-add.tsv holds the checked quotes, so the
# non-empty test above covers it, and the manifest must name it.
python3 - "$R/packs" <<'PY' || fail "packs/acg.json or packs/quotes.json does not match the pack files"
import hashlib, json, os, sys
d = sys.argv[1]
# Explicit exits, not assert: PYTHONOPTIMIZE strips asserts and the check would pass vacuously.
for manifest, required in (("acg.json", "acg-add.tsv"), ("quotes.json", "quotes-add.tsv"), ("it.json", "it-add.tsv"), ("beauty.json", "beauty-add.tsv"), ("meme.json", "meme-add.tsv")):     # quotes: docs/spec/lexicon-and-packs.md §7.2, §4.1, §4.2; IT+AI: docs/spec/lexicon-and-packs.md §4.2, §4.3; beauty: docs/spec/lexicon-and-packs.md §4.4, §8.3; meme: docs/spec/lexicon-and-packs.md §4.4, §9.3
    files = json.load(open(os.path.join(d, manifest), encoding="utf-8"))["files"]
    if required not in files:
        sys.exit(required + " is not in " + manifest)
    for name, meta in files.items():
        data = open(os.path.join(d, name), "rb").read()
        if hashlib.sha256(data).hexdigest() != meta["sha256"] or len(data) != meta["bytes"]:
            sys.exit(name + " does not match " + manifest)
PY
# The medical pack (docs/spec/lexicon-and-packs.md §4.4): off until chosen but always bundled (the list above requires its five files). medical.json must list
# medical-add.tsv, medical-boost.tsv and medical-protect.tsv, and every file it lists must match.
python3 - "$R/packs" <<'PY' || fail "packs/medical.json does not match the medical pack files"
import hashlib, json, os, sys
d = sys.argv[1]
files = json.load(open(os.path.join(d, "medical.json"), encoding="utf-8"))["files"]
for required in ("medical-add.tsv", "medical-boost.tsv", "medical-protect.tsv"):
    if required not in files:
        sys.exit(required + " is not in medical.json")
for name, meta in files.items():
    path = os.path.join(d, name)
    if not os.path.isfile(path):
        sys.exit(name + " is listed in medical.json but not bundled")
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != meta["sha256"] or len(data) != meta["bytes"]:
        sys.exit(name + " does not match medical.json")
PY
grep -q '^packs/medical-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no packs/medical-add.tsv paragraph"
# The law and regulation pack (docs/spec/lexicon-and-packs.md §4.4, §11): the same checks as the medical pack.
python3 - "$R/packs" <<'PY' || fail "packs/legal.json does not match the legal pack files"
import hashlib, json, os, sys
d = sys.argv[1]
files = json.load(open(os.path.join(d, "legal.json"), encoding="utf-8"))["files"]
for required in ("legal-add.tsv", "legal-boost.tsv", "legal-protect.tsv"):
    if required not in files:
        sys.exit(required + " is not in legal.json")
for name, meta in files.items():
    path = os.path.join(d, name)
    if not os.path.isfile(path):
        sys.exit(name + " is listed in legal.json but not bundled")
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != meta["sha256"] or len(data) != meta["bytes"]:
        sys.exit(name + " does not match legal.json")
PY
grep -q '^packs/legal-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no packs/legal-add.tsv paragraph"
# The astrology and divination pack (docs/spec/lexicon-and-packs.md §4.4, §12): the same checks as the legal pack.
python3 - "$R/packs" <<'PY' || fail "packs/astro.json does not match the astro pack files"
import hashlib, json, os, sys
d = sys.argv[1]
files = json.load(open(os.path.join(d, "astro.json"), encoding="utf-8"))["files"]
for required in ("astro-add.tsv", "astro-boost.tsv", "astro-protect.tsv"):
    if required not in files:
        sys.exit(required + " is not in astro.json")
for name, meta in files.items():
    path = os.path.join(d, name)
    if not os.path.isfile(path):
        sys.exit(name + " is listed in astro.json but not bundled")
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != meta["sha256"] or len(data) != meta["bytes"]:
        sys.exit(name + " does not match astro.json")
PY
grep -q '^packs/astro-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no packs/astro-add.tsv paragraph"
# The anime meme quote pack (docs/spec/lexicon-and-packs.md §4.4, §13): acgmeme.json must list acgmeme-add.tsv (the pack has no boost or protect
# table) and every file it lists is bundled with the same SHA-256 and length; the attribution file keeps its paragraph and the courtesy note.
python3 - "$R/packs" <<'PY' || fail "packs/acgmeme.json does not match the acgmeme pack files"
import hashlib, json, os, sys
d = sys.argv[1]
files = json.load(open(os.path.join(d, "acgmeme.json"), encoding="utf-8"))["files"]
if "acgmeme-add.tsv" not in files:
    sys.exit("acgmeme-add.tsv is not in acgmeme.json")
for name, meta in files.items():
    path = os.path.join(d, name)
    if not os.path.isfile(path):
        sys.exit(name + " is listed in acgmeme.json but not bundled")
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != meta["sha256"] or len(data) != meta["bytes"]:
        sys.exit(name + " does not match acgmeme.json")
PY
grep -q '^packs/acgmeme-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no packs/acgmeme-add.tsv paragraph"
grep -q 'miyago9267/mygo-searcher' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no miyago9267/mygo-searcher courtesy note"
grep -q '@miyago9267' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not thank @miyago9267"
grep -q 'packs/acg-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list packs/acg-add.tsv"
grep -q 'packs/it-add.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list packs/it-add.tsv"
grep -q '^packs/meme-add.tsv:' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file has no packs/meme-add.tsv paragraph"
grep -q '政府資料開放授權條款' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not carry the Open Government Data License notice for the IT+AI pack"
# docs/spec/lexicon-and-packs.md §2.14: the `補詞` rows take CC-CEDICT's Traditional headwords, which needs the publisher, the license, the version date, the URL and the scope.
for k in 'CC-CEDICT' 'MDBG' 'CC BY-SA 4.0' '2026-11-30' 'https://www.mdbg.net/chinese/dictionary?page=cc-cedict' 'only the Traditional headwords'; do
  grep -qF "$k" "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not carry '$k' for CC-CEDICT"
done
# docs/spec/lexicon-and-packs.md §2.7: the `萌典補詞` rows carry the headwords of the Ministry of Education's 《重編國語辭典修訂本》 (CC BY-ND 3.0 Taiwan). The four strings
# are checked inside the overlay-add.tsv paragraph only (from its `overlay-add.tsv:` line up to the next paragraph head, packs/acg-add.tsv:); other paragraphs already
# carry some of them, so a grep over the whole file would pass without this paragraph saying it.
OVL="$(awk '/^overlay-add\.tsv:/{p=1; print; next} /^packs\/acg-add\.tsv:/{p=0} p' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt")"
[ -n "$OVL" ] || fail "the attribution file has no overlay-add.tsv paragraph"
for k in '教育部' '重編國語辭典修訂本' 'CC BY-ND 3.0' '萌典補詞'; do
  printf '%s\n' "$OVL" | grep -qF "$k" || fail "the overlay-add.tsv paragraph of the attribution file does not carry '$k' for the 萌典補詞 rows"
done
# The names layer (docs/spec/models.md §3.5, §8.1): the bundled file is the committed one, and the attribution file names it with its three
# sources, the name-suggestion-index notice in full among them.
cmp -s "$R/names-add.tsv" "$ROOT/data/lexicon/names-add.tsv" || fail "Resources/names-add.tsv differs from data/lexicon/names-add.tsv"
# The reading term's exemptions (docs/spec/decoder.md §5): the core refuses to load a model without them, and the bundled file is the committed one.
cmp -s "$R/std-exempt.tsv" "$ROOT/data/lexicon/std-exempt.tsv" || fail "Resources/std-exempt.tsv differs from data/lexicon/std-exempt.tsv"
grep -q 'std-exempt.tsv' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list std-exempt.tsv"
# The rerank-protect words (docs/spec/lexicon-and-packs.md §2.12): the core refuses to load without them, and the bundled file is the committed one.
cmp -s "$R/rerank-protect.tsv" "$ROOT/data/lexicon/rerank-protect.tsv" || fail "Resources/rerank-protect.tsv differs from data/lexicon/rerank-protect.tsv"
# The courtesy note for the school names (the VanguardLexicon school-name list as a candidate source): its commit and license name.
for s in 'd2b587032607cbfb483e807c68ac551d298a521c' '木蘭寬鬆許可證第 2 版'; do
  grep -qF "$s" "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not have the school-name list note: $s"
done
for s in 'names-add.tsv' 'name-suggestion-index' '32 categories under' 'ac22bfd445b729b567070c1b0900be6d0c6ef924' 'Wikipedia contributors' '政府資料開放授權條款' 'Redistribution and use in source and binary forms' \
         '教育部統計處' '6091' '6089' \
         '國營臺灣鐵路股份有限公司' '33425' \
         '內政部國土測繪中心' '73225' '73226' '73230' '73233' \
         '臺北大眾捷運股份有限公司' '131734' '臺北市政府捷運工程局' '121140' \
         '桃園市政府桃園捷運公司' '128394' '臺中捷運股份有限公司' '144164' \
         '高雄市政府捷運工程局' '88233' '102184' \
         '衛生福利部中央健康保險署' '39280' '39281' '39282' \
         '勞動部勞工保險局' '6271' '國防部軍醫局' '136354' \
         '金融監督管理委員會' '6041' '金融監督管理委員會證券期貨局' '18419' '25036' '28568' '28567' '20765' '11545' \
         '金融監督管理委員會銀行局' '28775' '金融監督管理委員會保險局' '7186' \
         '文化部' '6242' '6244' '文化部影視及流行音樂產業局' '22213' \
         '原住民族委員會' '164242' '164266' '交通部觀光署' '38257' '7777' '經濟部產業發展署' '6848' \
         '農業部林業及自然保育署' '71520' '37675' '內政部國家公園署' '9963' '9968' \
         '臺北市市場處' '121594' '桃園市政府經濟發展局' '25965' '桃園市政府地政局' '46397' \
         '臺中市政府經濟發展局' '85028' '臺南市政府' '140066' '臺南市政府經濟發展局' '53634' '臺南市政府地政局' '53421' \
         '高雄市政府經濟發展局' '47005' '新北市政府地政局' '125432' '123714'; do
  grep -qF "$s" "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not have: $s"
done
# The models (hashes against data/*.sha256, and each is a row of models.tsv) are checked by check-models.sh above; the attribution file names each.
grep -q 'Google Books Ngram' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not carry the Google Books Ngram attribution"
grep -q 'tinylm.sjtl' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list tinylm.sjtl"
# The colloquial table (docs/spec/semantic-rerank.md §4.6, §4.7): the bundled table and attribution list are the ones recorded in git.
# The selftest (step 6 below, `--selftest`) then shows the term in effect on a sentence the shipping rerank gets wrong.
for pair in "colloquial-attribution.tsv:$R/LICENSES/colloquial-attribution.tsv"; do
  recorded="$(awk 'NR == 1 { print $1 }' "$ROOT/data/${pair%%:*}.sha256")"
  [[ "$recorded" =~ ^[0-9a-f]{64}$ ]] || fail "data/${pair%%:*}.sha256 holds no SHA-256"
  [ "$(shasum -a 256 "${pair#*:}" | awk '{ print $1 }')" = "$recorded" ] || fail "${pair#*:} does not match data/${pair%%:*}.sha256"
done
# The Kneser-Ney side file (docs/spec/models.md §3.5, §8.1): against the hash recorded in git, like tinylm.sjtl; the bundled selftest then
# shows the small model paired with it (a mismatch would leave 語意校正 off).
grep -q 'kn.sjkn' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list kn.sjkn"
# The update keys (docs/spec/macos-autokey.md §2): in the input method's Info.plist only, and there all or none, with these values. No string names
# the upstream project's bundle ID, signing team, feed or key in any executable. The attribution (NOTICE, LICENSES, the About page) names
# BopoMola on purpose, so the name itself is not searched for.
while IFS= read -r -d '' f; do
  K="$(python3 -I -c 'import plistlib, sys
print(" ".join(sorted(k for k in plistlib.load(open(sys.argv[1], "rb")) if k.startswith("SU") or k == "ShanjieUpdateBuild")))' "$f")" || fail "cannot read $f"
  [ -z "$K" ] || [ "$f" = "$PLIST" ] || fail "$f sets $K"
done < <(find "$APP" -name Info.plist -not -path '*/Sparkle.framework/*' -print0)
FEED="${UPDATE_TEST_FEED:-https://raw.githubusercontent.com/1cscar/autokey/autokey/macos/updates.xml}" \
KEY="${UPDATE_TEST_KEY:-$(cat "$ROOT/macos/update-key.pub")}" UPDATES="${UPDATES:-}" python3 -I - "$PLIST" <<'PY' || fail "the update keys of the input method"
import os, plistlib, sys
got = {k: v for k, v in plistlib.load(open(sys.argv[1], "rb")).items() if k.startswith("SU")}
want = {"SUFeedURL": os.environ["FEED"], "SUPublicEDKey": os.environ["KEY"], "SURequireSignedFeed": True, "SUVerifyUpdateBeforeExtraction": True,
        "SUAllowsKeyRotationBeforeExtraction": False, "SUAllowsPackageUpdates": False, "SUAllowsAutomaticUpdates": False,
        "SUEnableAutomaticChecks": False, "SUEnableSystemProfiling": False}
if got != want and (got or os.environ["UPDATES"]):
    sys.exit("error: the update keys are not exactly the published ones: %s" % sorted(k for k in got.keys() | want.keys() if got.get(k) != want.get(k)))
PY
UPDATER="$APP/Contents/Helpers/autokey 更新.app"
FRAMEWORK="$UPDATER/Contents/Frameworks/Sparkle.framework"
SP="$(find "$APP" -iname '*sparkle*' -not -path "$FRAMEWORK/*" -not -path "$FRAMEWORK" -not -name Sparkle-MIT.txt -print -quit)"
[ -z "$SP" ] || fail "Sparkle outside autokey 更新.app: $SP"
[ ! -e "$APP/Contents/Frameworks" ] || fail "the bundle has a Frameworks folder"
while IFS= read -r -d '' f; do
  [[ "$(file -b "$f")" == Mach-O* ]] || continue
  STR="$(strings -a - "$f")" || fail "strings $f"
  for w in com.nyanako 2LJ882GPY8 bopomola.dev Nanako0129/BopoMola/main; do
    ! grep -qF "$w" <<<"$STR" || fail "$f contains $w"
  done
  LINKS="$(otool -L "$f")" || fail "otool -L $f"
  case "$f" in "$UPDATER"/*) ;; *) ! grep -q 'Sparkle.framework' <<<"$LINKS" || fail "$f links Sparkle" ;; esac
done < <(find "$APP" -type f -perm -u+x -print0)
for f in Sparkle-MIT.txt NOTICE BopoMola-Apache-2.0.txt BopoMola-pinyin-Apache-2.0.txt LICENSE; do
  [ -s "$APP/Contents/Resources/LICENSES/$f" ] || fail "Resources/LICENSES/$f is missing"
done
# No file names the account that built it (docs/spec/macos-autokey.md §1).
HOMES="$(LC_ALL=C find "$APP" -type f -exec grep -laE "/Users/[A-Za-z0-9._-]+" {} +)" || true
[ -z "$HOMES" ] || fail "the bundle carries a home folder path: $HOMES"
# The Ministry of Education's notices of use for the two dictionaries (docs/spec/decoder.md §8.7): the bundled copies are the committed ones, whole.
# The English table's source notices (docs/spec/english-mixed.md §16.5), whole.
for f in ESDB-Copyright.txt Linguist-MIT.txt Homebrew-BSD-2-Clause.txt GoogleBooksNgram-CC-BY-3.0.txt SymSpell-MIT.txt; do
  cmp -s "$R/LICENSES/$f" "$ROOT/LICENSES/$f" || fail "Resources/LICENSES/$f differs from LICENSES/$f"
done
for f in MOE-dict-revised-terms.txt MOE-dict-concised-terms.txt; do
  cmp -s "$R/LICENSES/$f" "$ROOT/LICENSES/$f" || fail "Resources/LICENSES/$f differs from LICENSES/$f"
done
# The trigram tables (trigram-core; the formal profile's trigram.sjt3 and the chat profile's trigram-chat.sjt3): both listed in the attribution file.
grep -q 'trigram.sjt3' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list trigram.sjt3"
grep -q 'trigram-chat.sjt3' "$R/LICENSES/CC-BY-SA-4.0-attribution.txt" || fail "the attribution file does not list trigram-chat.sjt3"
echo "check 2: ok"

# --- 3: signature: valid, exactly the three App Sandbox entitlements on the app (docs/spec/install-and-update.md §2.3,
# scripts/check-entitlements.sh), and the layout and permissions of docs/spec/install-and-update.md §2.4, §2.5, §7.2, ad-hoc: no hardened runtime and no Team.
# No XPC service anywhere (the system has nothing to remember by path), looked for first: a stray one also breaks the seals.
[ -z "$(find "$APP" -name '*.xpc')" ] || fail "the bundle contains an .xpc"
codesign --verify --strict --deep "$APP" || fail "codesign --verify --strict --deep"
"$ROOT/scripts/check-entitlements.sh" "$APP" || fail "entitlements"
# Contents/Helpers holds exactly the enable helper, autokey 設定.app and autokey 更新.app; the enable helper carries no entitlements.
ENABLE="$APP/Contents/Helpers/autokey"
SETTINGS_APP="$APP/Contents/Helpers/autokey 設定.app"
[ -e "$ENABLE" ] && [ -d "$SETTINGS_APP" ] \
  && [ "$(find "$APP/Contents/Helpers" -mindepth 1 -maxdepth 1 -print0 | tr -cd '\000' | wc -c)" -eq 3 ] && [ -d "$UPDATER" ] \
  || fail "Contents/Helpers is not exactly autokey, autokey 設定.app and autokey 更新.app"
[ -f "$ENABLE" ] && [ ! -L "$ENABLE" ] && [ -x "$ENABLE" ] && [ "$(stat -f '%Lp' "$ENABLE")" = 755 ] \
  || fail "the enable helper is not a regular executable with mode 755"
[[ "$(file -b "$ENABLE")" == Mach-O*" executable "* ]] || fail "the enable helper is not a Mach-O executable"
codesign --verify --strict "$ENABLE" || fail "codesign --verify --strict: $ENABLE"
[ -z "$(codesign -d --entitlements - "$ENABLE" 2>/dev/null || true)" ] || fail "$ENABLE carries entitlements"
grep -qx "Identifier=$ID.enable" <<<"$(codesign -dv --verbose=2 "$ENABLE" 2>&1)" \
  || fail "the enable helper's signing identifier is not $ID.enable"
# autokey 設定.app (docs/spec/macos-shell.md §9.1, §9.4): LSUIElement, its own ID, the input method's build ID, a valid signature with exactly
# app-sandbox and inherit (check-entitlements.sh). The settings program carries nothing else of the input method's (no
# core symbols); the input method does not link SwiftUI.
SPLIST="$SETTINGS_APP/Contents/Info.plist"
plutil -lint "$SPLIST" >/dev/null || fail "the settings program's Info.plist does not lint"
[ "$(pb CFBundleIdentifier "$SPLIST")" = "$ID.settings" ] || fail "the settings program's bundle ID is not $ID.settings"
[ "$(plutil -extract LSUIElement raw -expect bool -o - "$SPLIST" 2>/dev/null)" = true ] || fail "the settings program is not LSUIElement"
SBUILD="$(pb ShanjieBuildID "$SPLIST")"
[ -n "$SBUILD" ] && [ "$SBUILD" = "$(pb ShanjieBuildID "$PLIST")" ] || fail "ShanjieBuildID is missing or differs between the input method and autokey 設定.app"
# No way in but the input method's spawn: no URL scheme, document type or service that LaunchServices could open it with.
for k in CFBundleURLTypes CFBundleDocumentTypes NSServices; do
  ! pb "$k" "$SPLIST" >/dev/null 2>&1 || fail "the settings program's Info.plist declares $k"
done
SEXE="$SETTINGS_APP/Contents/MacOS/$(pb CFBundleExecutable "$SPLIST")"
[ -f "$SEXE" ] && [ -x "$SEXE" ] || fail "the settings program's executable is missing"
codesign --verify --strict "$SETTINGS_APP" || fail "codesign --verify --strict: $SETTINGS_APP"
grep -qx "Identifier=$ID.settings" <<<"$(codesign -dv --verbose=2 "$SETTINGS_APP" 2>&1)" \
  || fail "the settings program's signing identifier is not $ID.settings"
SSYMS="$(nm -U "$SEXE" 2>/dev/null)" || fail "nm $SEXE"
grep -q ' _main$' <<<"$SSYMS" || fail "nm $SEXE lists no _main (the core-symbol check below would pass on empty output)"
! grep -q '_shanjie_engine_' <<<"$SSYMS" || fail "the settings program carries the core"
ILIBS="$(otool -L "$APP/Contents/MacOS/autokey")" || fail "otool -L the input method"
! grep -q SwiftUI <<<"$ILIBS" || fail "the input method links SwiftUI (the settings window belongs to autokey 設定.app)"
# autokey 更新.app (docs/spec/macos-autokey.md §2): its own ID and version, no Dock icon, no entitlements, no way to be opened by a link or a file type.
UPLIST="$UPDATER/Contents/Info.plist"
plutil -lint "$UPLIST" >/dev/null || fail "the updater's Info.plist does not lint"
[ "$(pb CFBundleIdentifier "$UPLIST")" = "$ID.updater" ] || fail "the updater's bundle ID is not $ID.updater"
[ "$(pb CFBundleVersion "$UPLIST")" = "$(pb CFBundleVersion)" ] || fail "the updater has another version"
[ "$(plutil -extract LSUIElement raw -expect bool -o - "$UPLIST" 2>/dev/null)" = true ] || fail "the updater is not LSUIElement"
for k in CFBundleURLTypes CFBundleDocumentTypes NSServices; do
  ! pb "$k" "$UPLIST" >/dev/null 2>&1 || fail "the updater's Info.plist declares $k"
done
for code in "$FRAMEWORK/Versions/B/Autoupdate" "$FRAMEWORK/Versions/B/Updater.app" "$FRAMEWORK" "$UPDATER"; do
  codesign --verify --strict "$code" || fail "codesign --verify --strict: $code"
  [ -z "$(codesign -d --entitlements - "$code" 2>/dev/null || true)" ] || fail "$code carries entitlements"
done
[ "$(pb CFBundleShortVersionString "$FRAMEWORK/Versions/B/Resources/Info.plist")" = "$(python3 -I -c 'import json, sys
print(next(p["state"]["version"] for p in json.load(open(sys.argv[1]))["pins"] if p["identity"] == "sparkle"))' "$ROOT/macos/Package.resolved")" ] \
  || fail "Sparkle is not the version of macos/Package.resolved"
# Permissions (docs/spec/install-and-update.md §2.4: a zip extracted under umask 077 once gave 0700 bundles): a root-owned copy in
# /Library must be readable and runnable by every user and changeable by nobody else. Symlinks are left out of the write
# check: their own mode is not used.
# Symbolic links are left out: macOS ignores a link's own mode, and ditto -x creates links with the extracting umask
# (release.yml extracts under umask 077, so every link in the checked copy is lrwx------; dry run 2026-10-20).
BAD=$(find "$APP" ! -type l ! -perm -o+r -print -quit)
[ -z "$BAD" ] || fail "a file in the bundle lacks o+r: $BAD"
[ -z "$(find "$APP" -type d ! -perm -o+x)" ] || fail "a directory in the bundle lacks o+x"
[ -z "$(find "$APP" -type f -perm -u+x ! -perm -o+x)" ] || fail "an executable in the bundle lacks o+x"
[ -z "$(find "$APP" ! -type l \( -perm -g+w -o -perm -o+w \))" ] || fail "a file in the bundle is writable by group or others"
[ -z "$(find "$APP" \( -perm -u+s -o -perm -g+s \))" ] || fail "a file in the bundle is setuid or setgid"
# Contract ITEM-E §3.7 F9(a): the test-only tinylm-force-route-a feature must never ship in the app binary.
# Capture `nm` first so `set -o pipefail` + `grep -q` SIGPIPE can never fail open, and fail closed if `nm` fails.
NM_OUT="$(nm "$BIN")" || fail "nm failed on $BIN"
if grep -q 'SHANJIE_FORCE_ROUTE_A' <<< "$NM_OUT"; then
  fail "the executable carries SHANJIE_FORCE_ROUTE_A (built with tinylm-force-route-a)"
fi
echo "check 3: ok"

if [ "${SKIP_RUN:-}" = 1 ]; then
  echo "check 6: skipped (SKIP_RUN=1; the bundle was not run)"
  exit 0
fi
if [ "${CI:-}" != true ] && [ "$ID" = "$SHIPPING_ID" ]; then
  fail "check 6 refused: running a shipping-ID build outside CI creates ~/Library/Containers/$SHIPPING_ID before the app is installed. Use SKIP_RUN=1 for checks 2 and 3."
fi

# --- 6: selftest and refused arguments, with no side effects. The sandbox container the first run creates is not part of
# this comparison; CI checks it before and after separately (docs/spec/install-and-update.md §10.2).
snapshot() {
  ls -laR "$HOME/Library/Input Methods" 2>&1 || true
  shasum -a 256 "$HOME/Library/Preferences/io.github.1cscar.inputmethod.autokey.plist" 2>&1 || true
  swift - <<'EOF'
import Carbon
let all = TISCreateInputSourceList(nil, true)?.takeRetainedValue() as? [TISInputSource] ?? []
func prop(_ s: TISInputSource, _ k: CFString) -> String {
    guard let p = TISGetInputSourceProperty(s, k) else { return "-" }
    let v = Unmanaged<AnyObject>.fromOpaque(p).takeUnretainedValue()
    return (v as? String) ?? ((v as? Bool).map { $0 ? "1" : "0" } ?? "?")
}
for s in all {
    print(prop(s, kTISPropertyInputSourceID), prop(s, kTISPropertyInputModeID), prop(s, kTISPropertyInputSourceIsEnabled))
}
EOF
}
BEFORE="$(snapshot)"
[ -n "$BEFORE" ] || fail "empty system snapshot"

"$BIN" --selftest || fail "--selftest exited $?"
for args in "foo" "--selftest x" "install x" "--SELFTEST" "-selftest" "Install" "--install" ""; do
  rc=0
  if [ -z "$args" ]; then "$BIN" "" 2>/dev/null || rc=$?; else read -ra A <<<"$args"; "$BIN" "${A[@]}" 2>/dev/null || rc=$?; fi
  [ "$rc" -ne 0 ] || fail "arguments '$args' were accepted"
done
for arg in "foo" "" "--help"; do
  rc=0
  "$ENABLE" "$arg" 2>/dev/null || rc=$?
  [ "$rc" -eq 2 ] || fail "the enable helper did not reject argument '$arg' with exit 2 (got $rc)"
done

AFTER="$(snapshot)"
[ "$BEFORE" = "$AFTER" ] || fail "Input Methods, the preferences file or the input source list changed"
echo "check 6: ok"
