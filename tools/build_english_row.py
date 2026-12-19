"""Builds data/english-row.txt, the words of the English candidates (docs/spec/mobile-scheme.md §11).

Input: the two frequency files of SymSpell (MIT; counts from Google Books Ngram, CC BY 3.0, over the words of SCOWL).
  https://github.com/wolfgarbe/SymSpell  (commit and hashes below)
Usage: python3 -I tools/build_english_row.py DIR   (DIR holds the two files; the hashes are checked)

Output: `word q` per line, sorted by bytes, then one `>word next q next q ...` line per word with followers.
q = round(4 * log2(count)); q 0 marks a word that is known but never offered (data/english-nopredict.txt).
"""
import collections
import hashlib
import math
import os
import re
import sys

COMMIT = "91fe939e9c1259813ee817e95239629c5badf8ec"
WORDS = ("frequency_dictionary_en_82_765.txt", "c604e1121e398ae7c7fbf777f11e0a0f2fa66eda932cb9fba1321466cf3acd7b")
PAIRS = ("frequency_bigramdictionary_en_243_342.txt", "fd892a160184101dd7ae807ac5a302d01fcea1c47304181a8ed7ed9c94545bcd")
FOLLOWERS = 32
# The source lists contractions with a placeholder count.
CONTRACTIONS = dict.fromkeys("i'm don't it's that's you're can't didn't i've i'll doesn't let's there's we're isn't they're he's".split(), 400_000_000)
CONTRACTION_OTHER = 60_000_000
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def read(folder, spec):
    with open(os.path.join(folder, spec[0]), "rb") as f:
        raw = f.read()
    if hashlib.sha256(raw).hexdigest() != spec[1]:
        sys.exit(f"{spec[0]}: wrong sha256")
    return [line.split(" ") for line in raw.decode("utf-8-sig").splitlines() if line]


def q(count):
    return round(4 * math.log2(count))


def main():
    folder = sys.argv[1]
    with open(os.path.join(ROOT, "data", "english-nopredict.txt"), encoding="utf-8") as f:
        hidden = {w.strip().lower() for w in f if w.strip() and not w.startswith("#")}
    ok = re.compile(r"[a-z]+('[a-z]+)?\Z")
    words = {}
    for w, n in read(folder, WORDS):
        if not ok.match(w) or (len(w) == 1 and w not in "ai"):
            continue
        n = CONTRACTIONS.get(w, CONTRACTION_OTHER) if "'" in w else int(n)
        words[w] = 0 if w in hidden else q(n)
    for w, n in CONTRACTIONS.items():
        words.setdefault(w, q(n))
    after = collections.defaultdict(list)
    for a, b, n in read(folder, PAIRS):
        if words.get(b) and words.get(a) and "'" not in a + b:
            after[a].append((-int(n), b))
    out = [
        f"# english-row.txt | tools/build_english_row.py | SymSpell {COMMIT} (MIT) | Google Books Ngram (CC BY 3.0), changed: counts as 4*log2 | SCOWL",
        f"# sha256 {WORDS[0]}={WORDS[1]} {PAIRS[0]}={PAIRS[1]}",
    ]
    out += [f"{w} {n}" for w, n in sorted(words.items(), key=lambda x: x[0].encode())]
    for a in sorted(after):
        out.append(f">{a} " + " ".join(f"{b} {q(-n)}" for n, b in sorted(after[a])[:FOLLOWERS]))
    with open(os.path.join(ROOT, "data", "english-row.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(len(words), "words,", sum(min(len(v), FOLLOWERS) for v in after.values()), "pairs")


main()
