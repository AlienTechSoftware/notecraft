#!/usr/bin/env bash
# Regression cases for the infrastructure-only retry in the desktop test matrix.
set -euo pipefail
source .github/scripts/ci-retry.sh
log=$(mktemp)
trap 'rm -f "$log"' EXIT

check() {
  local expected=$1 platform=$2 actual=no
  shift 2
  printf '%s\n' "$@" > "$log"
  if retry_infrastructure "$platform" "$log"; then actual=yes; fi
  if [[ "$actual" != "$expected" ]]; then
    printf 'Expected retry=%s for %s:\n' "$expected" "$platform" >&2
    cat "$log" >&2
    exit 1
  fi
}

attach='hdiutil: attach failed - Resource temporarily unavailable'
dmg='test self_update::tests::the_new_bundle_replaces_the_running_one ... FAILED'
other='test app::page_open_tests::protected_batch_keeps_recovery_separate_and_handles_nested_picks_once ... FAILED'
disk='error: No space left on device (os error 28)'
check yes macOS "$dmg" "$attach"
check no macOS "$dmg"
check no macOS "$attach"
check no macOS "$dmg" "$attach" "$other"
check no macOS "$other"
check no Windows "$disk"
check yes Linux "$disk"
check yes Linux 'process did not exit successfully (signal: 7, SIGBUS: access to undefined memory)'
check no Linux "$other" "$disk"
check no Linux 'test result: FAILED. 1 failed' "$disk"
check no Linux 'error: could not compile'
echo 'Desktop CI retry checks passed.'
