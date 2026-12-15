#!/usr/bin/env bash
# The test log is input data. A failed assertion must not turn green on a retry.
retry_infrastructure() {
  local platform=$1 log=$2 failed
  case "$platform" in
    macOS)
      # Only the diskimages-helper outage from #839, never a second failing test.
      failed=$(grep -E '^test .* \.\.\. FAILED$' "$log" | sort -u) || return 1
      [[ "$failed" == 'test self_update::tests::the_new_bundle_replaces_the_running_one ... FAILED' ]] &&
        grep -Fq 'hdiutil: attach failed - Resource temporarily unavailable' "$log"
      ;;
    Linux)
      if grep -Eq '^test .* \.\.\. FAILED|^test result: FAILED' "$log"; then return 1; fi
      grep -Eq 'No space left on device|IO failure on output stream|Bus error|signal:? 7([^0-9]|$)' "$log"
      ;;
    *) return 1 ;;
  esac
}
