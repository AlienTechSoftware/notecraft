#!/usr/bin/env bash
set -euo pipefail

assert_plan() {
  local expected=$1 workspace=$2 published=$3 actual
  actual=$(bash .github/scripts/nightly-version.sh "$workspace" <<<"$published")
  if [[ "$actual" != "$expected" ]]; then
    printf 'Expected %s for workspace %s, got %s\n' "$expected" "$workspace" "$actual" >&2
    return 1
  fi
}

# A failed nightly advanced main. Only published version tags count.
assert_plan '0.0.30 0.0.31 true' 0.0.35 $'v0.0.29\nv0.0.30\nv0.0.31-rc.1'
# A retry can already have the selected version on main, with or without a tag.
assert_plan '0.0.30 0.0.31 false' 0.0.31 'v0.0.30'
# Compare each numeric component, independent of the release list order.
assert_plan '0.10.9 0.10.10 true' 0.9.99 $'v0.10.9\nv0.9.99\nv0.10.8'
# A repository with no published version starts from the workspace's patch series.
assert_plan 'none 0.0.10 true' 0.0.9-rc.1 $'non-version\nv0.0.9-rc.1'
echo 'Nightly version selection passed.'
