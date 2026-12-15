#!/usr/bin/env bash
# Use exactly the same targets, features and profile for build, tests and any retry.
set -euo pipefail
source .github/scripts/ci-retry.sh
tests=(cargo --config .github/ci-test.toml test --workspace --locked --features notecraft/voice)
case "$1" in
  build) exec "${tests[@]}" --no-run --timings ;;
  tests) ;;
  *) exit 2 ;;
esac

if [[ "$RUNNER_OS" == Windows ]]; then exec "${tests[@]}"; fi
log=$(mktemp)
trap 'rm -f "$log"' EXIT
if "${tests[@]}" 2>&1 | tee "$log"; then exit 0; else status=$?; fi
if ! retry_infrastructure "$RUNNER_OS" "$log"; then exit "$status"; fi
echo "::warning::Retrying once after a $RUNNER_OS infrastructure failure"
"${tests[@]}"
