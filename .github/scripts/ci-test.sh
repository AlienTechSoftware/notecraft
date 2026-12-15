#!/usr/bin/env bash
# Use exactly the same targets, features and profile for build, tests and any retry.
set -euo pipefail
tests=(cargo --config .github/ci-test.toml test --workspace --locked --features notecraft/voice)
case "$1" in
  build) exec cargo xtask devx-time build -- "${tests[@]}" --no-run --timings ;;
  tests)
    # Keep Windows in the Actions shell. Resolving bash from native xtask can start WSL.
    if [[ "$RUNNER_OS" == Windows ]]; then
      # The notebook tests create thousands of files. Use the runner's scratch drive
      # alongside the checkout instead of the user profile on the system drive.
      export TMP="$RUNNER_TEMP" TEMP="$RUNNER_TEMP"
      exec cargo xtask devx-time tests -- "${tests[@]}"
    fi
    exec cargo xtask devx-time tests -- bash .github/scripts/ci-retry.sh "${tests[@]}"
    ;;
  *) exit 2 ;;
esac
