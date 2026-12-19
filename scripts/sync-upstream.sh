#!/usr/bin/env bash
# Merges one upstream commit into a new branch and checks that this product's identity survived (docs/upstream-sync.md). Never pushes.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
UPSTREAM=https://github.com/Nanako0129/BopoMola.git

check() {
  local bad=0
  grep -q '^pub const UPDATES_ENABLED: bool = false;' windows/proto/src/lib.rs || { echo "FAIL: UPDATES_ENABLED is not false" >&2; bad=1; }
  if git grep -nE 'FB841E3C|Program Files\\+Shanjie|Name="Shanjie"|Uninstall\\Shanjie' -- windows scripts/windows >&2; then
    echo "FAIL: upstream installer identity" >&2; bad=1
  fi
  if git grep -nE 'w?"善解輸入法|Name="善解輸入法' -- windows scripts/windows >&2; then
    echo "FAIL: upstream product name" >&2; bad=1
  fi
  cargo test --locked -p shanjie-win-proto ids:: || bad=1
  cargo test --locked -p shanjie-win-proto --features release-ids ids:: || bad=1
  return $bad
}

[ $# -eq 1 ] || { echo "usage: $0 <upstream commit> | --check" >&2; exit 2; }
if [ "$1" = --check ]; then check; echo "identity OK"; exit 0; fi
[ -z "$(git status --porcelain)" ] || { echo "the work tree is not clean" >&2; exit 1; }
git fetch --no-tags "$UPSTREAM" "$1"
commit=$(git rev-parse FETCH_HEAD)
git switch -c "sync/${commit:0:12}"
git merge --no-ff --no-edit "$commit" || { echo "conflicts: resolve, commit, then run $0 --check" >&2; exit 1; }
check
echo "merged $commit; run the tests of CONTRIBUTING.md before merging this branch"
