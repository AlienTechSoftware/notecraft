#!/usr/bin/env bash
# Build or run one part of the workspace tests. Use exactly the same targets, features and
# profile for the build, the tests and any retry.
#
#   build|tests PART [TENTHS]
#   parts PLATFORM             the parts of one platform, read from the matrix in ci.yml
#
# A platform's parts together run what `cargo test --workspace` runs, each test once:
#   main       everything but the UI suite (crates/ui-egui/tests/ui.rs)
#   lib, rest  main on two runners: the unit tests of the libraries, and everything else
#   ui, ui-*   nothing else
# TENTHS, such as 4-10, adds that share of the UI suite to any part. test-ci-parts.sh asks this
# script what each part of ci.yml runs, and fails if a test is left out or runs twice.
#
# Parts select targets, never packages. With -p or --exclude Cargo unifies other features, and
# the dependencies in the cache no longer fit.
set -euo pipefail

tests=(cargo --config .github/ci-test.toml test --workspace --locked --features notecraft/voice)
examples=(cargo --config .github/ci-test.toml build --workspace --locked --features notecraft/voice --examples --profile test)
ui_suite=ui

# One line per part: its name and, if it has one, its share of the UI suite.
parts() {
  awk -v platform="$1" '
    function flush() { if (part != "") print part (ui == "" ? "" : " " ui); part = ui = "" }
    $1 == "-" { flush(); host = $2 == "host:" ? substr($3, 2) : "" }
    $1 == "runs-on:" { flush(); host = "" }
    host == platform && $1 == "part:" { part = $2 }
    host == platform && $1 == "ui:" { ui = $2 }
  ' .github/workflows/ci.yml
}

workspace_metadata() {
  cargo metadata --no-deps --locked --format-version 1
}

# The option that selects each integration test, tested example or benchmark but the UI suite.
other_suites() {
  workspace_metadata |
    jq -r --arg ui "$ui_suite" '[.packages[].targets[] | select(.test) | (.kind[0] | select(. == "test" or . == "example" or . == "bench")) as $kind
      | select(.name != $ui) | "--\($kind)=\(.name)"] | unique[]' |
    tr -d '\r'
}

list_ui_tests() {
  "${tests[@]}" --test "$ui_suite" -- --list --format terse | tr -d '\r' | sed -n 's/: test$//p'
}

timed() {
  local phase=$1
  shift
  cargo xtask devx-time "$phase" -- "$@"
}

run() {
  local phase=$1
  shift
  # Keep Windows in the Actions shell. Resolving bash from native xtask can start WSL.
  if [[ "$RUNNER_OS" == Windows ]]; then
    timed "$phase" "${tests[@]}" "$@"
  else
    timed "$phase" bash .github/scripts/ci-retry.sh "${tests[@]}" "$@"
  fi
}

# Tests are dealt out in turn like cards to ten hands, so each tenth gets a mix of quick and slow ones.
run_ui_tenths() {
  local first=$1 last=$2 all mine runs=1 i name names
  if (( first == 1 && last == 10 )); then
    run ui-tests --test "$ui_suite"
    return
  fi
  all=$(list_ui_tests)
  mine=$(awk -v first="$first" -v last="$last" '{ hand = (NR - 1) % 10 + 1 } hand >= first && hand <= last' <<< "$all")
  if [[ -z "$mine" ]]; then
    echo "::error::Tenths $first to $last of the UI suite are empty"
    return 1
  fi
  # Windows limits a command line to 32767 characters.
  if [[ "$RUNNER_OS" == Windows ]]; then runs=$(( ${#mine} / 28000 + 1 )); fi
  echo "UI suite, tenths $first to $last: $(wc -l <<< "$mine") of $(wc -l <<< "$all") tests in $runs run(s)"
  for (( i = 0; i < runs; i++ )); do
    names=()
    while IFS= read -r name; do names+=("$name"); done < <(awk -v runs="$runs" -v i="$i" 'NR % runs == i' <<< "$mine")
    run ui-tests --test "$ui_suite" -- --exact "${names[@]}"
  done
}

main() {
  local mode=$1 part=$2 tenths=${3:-} line others=() ui=()
  if [[ "$mode" == parts ]]; then
    parts "$part"
    return
  fi
  if [[ -n "$tenths" && ! "$tenths" =~ ^([1-9]|10)-([1-9]|10)$ ]] || [[ "$part" == ui* && -z "$tenths" ]]; then
    echo "::error::'$tenths' is not a share of the UI suite. Use tenths, such as 1-10 or 4-6." >&2
    return 2
  fi
  if [[ -n "$tenths" ]]; then ui=(--test "$ui_suite"); fi
  if [[ "$part" == main || "$part" == rest ]]; then
    while IFS= read -r line; do others+=("${line%%=*}" "${line#*=}"); done < <(other_suites)
    if (( ${#others[@]} == 0 )); then
      echo "::error::No integration tests found"
      return 1
    fi
  fi
  if [[ "$mode" == tests && "$RUNNER_OS" == Windows ]]; then
    # The notebook tests create thousands of files. Use the runner's scratch drive
    # alongside the checkout instead of the user profile on the system drive.
    export TMP="$RUNNER_TEMP" TEMP="$RUNNER_TEMP"
  fi

  case "$mode:$part" in
    # Without a target selection Cargo builds every target, the examples and the UI suite included.
    build:main) timed build "${tests[@]}" --no-run --timings ;;
    build:lib) timed build "${tests[@]}" --lib ${ui[@]+"${ui[@]}"} --no-run --timings ;;
    build:rest)
      timed build "${tests[@]}" --bins "${others[@]}" ${ui[@]+"${ui[@]}"} --no-run --timings
      timed examples "${examples[@]}"
      ;;
    build:ui | build:ui-*) timed build "${tests[@]}" "${ui[@]}" --no-run --timings ;;
    tests:main) run tests --lib --bins "${others[@]}" ;;
    tests:lib) run tests --lib ;;
    tests:rest) run tests --bins "${others[@]}" ;;
    tests:ui | tests:ui-*) ;;
    *)
      echo "usage: bash .github/scripts/ci-test.sh build|tests PART [TENTHS], or parts PLATFORM" >&2
      return 2
      ;;
  esac
  if [[ "$mode" == tests ]]; then
    if [[ -n "$tenths" ]]; then run_ui_tenths "${tenths%-*}" "${tenths#*-}"; fi
    if [[ "$part" == main || "$part" == rest ]]; then run doc-tests --doc; fi
  fi
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then main "$@"; fi
