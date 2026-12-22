#!/usr/bin/env bash
# Tests for check-pii.sh base handling: the scan must read the files a push
# adds, not diff a commit against itself. The fake identifier is assembled
# from pieces so this script does not trip the scan it tests.
set -euo pipefail

scanner=$PWD/SKILLS/nc-devx/scripts/check-pii.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
git init -q -b main
git config user.email test@example.invalid
git config user.name "PII scanner test"

echo "clean" > notes.md
git add notes.md
git commit -qm "clean"
base=$(git rev-parse HEAD)

printf 'identifier %s-%s-%s\n' 123 45 6789 >> notes.md
git add notes.md
git commit -qm "adds a fake identifier"

failures=0
expect() {
  local what=$1 want=$2
  shift 2
  local status=0
  "$@" > /dev/null 2>&1 || status=$?
  if [[ "$status" != "$want" ]]; then
    printf 'Expected %s to exit %s, got %s\n' "$what" "$want" "$status" >&2
    failures=$((failures + 1))
  fi
}

# The push case: base is the previous head, so the added line is scanned.
expect "scan against the previous head" 1 bash "$scanner" "$base"
# The old push behaviour, kept as a control: diffing HEAD against itself
# scans nothing. CI must never pass this base on a push.
expect "scan against HEAD itself (control)" 0 bash "$scanner" HEAD
# An all-zero base (GitHub's first-push marker) scans the whole tree.
expect "scan against an all-zero base" 1 bash "$scanner" 0000000000000000000000000000000000000000
# A missing base fails closed instead of scanning nothing.
expect "scan against a missing base" 1 bash "$scanner" no-such-ref

if [[ "$failures" -gt 0 ]]; then
  printf '%s PII scanner test(s) failed\n' "$failures" >&2
  exit 1
fi
echo "check-pii base handling: all tests passed"
