#!/usr/bin/env bash
# The parts of the build/test matrix must run every test of the workspace once, on every platform.
#
# This asks ci-test.sh for the cargo commands of each part in ci.yml, without running them, and
# compares what they select with cargo's own list of targets. It then breaks the selection in each
# way it should catch, and checks that it does.
#
# It cannot see inside a test program or a runner: whether a selected test really ran shows only in
# the job logs, so compare the passed and ignored counts there when the parts change.
set -euo pipefail
source .github/scripts/ci-test.sh

base="${tests[*]}"
example_build="${examples[*]}"
# Stand-ins for the steps that need a build. The UI list is long enough for two Windows runs per part.
timed() { shift && printf '%s\n' "$*"; }
list_ui_tests() { awk 'BEGIN { for (i = 1; i <= 901; i++) printf "ui_test_%03d_%0100d\n", i, 0 }'; }
all_ui=$(list_ui_tests)
metadata=$(workspace_metadata)
workspace_metadata() { printf '%s\n' "$metadata"; }

fail() {
  echo "$*" >&2
  exit 1
}

# The commands of one mode of every part, one per line, without the retry wrapper.
commands() {
  local mode=$1 platform=$2 matrix=$3 part tenths os=Linux
  if [[ "$platform" == windows ]]; then os=Windows; elif [[ "$platform" == macos ]]; then os=macOS; fi
  while read -r part tenths; do
    (RUNNER_OS=$os RUNNER_TEMP=/tmp main "$mode" "$part" "$tenths") || return 1
  done <<< "$matrix" | sed -e 's|^bash .github/scripts/ci-retry.sh ||' -e '/^UI suite, tenths/d'
}

# What the commands select: "lib NAME", "test NAME" and so on, "ui NAME" for each test of the UI
# suite and "doc" for the doc tests. Fails on a command or option it does not know.
selected() {
  local line word kind args
  while IFS= read -r line; do
    [[ -n "$line" ]] || continue
    if [[ "$line" == "$example_build" ]]; then
      targets example
      continue
    fi
    [[ "$line" == "$base"* ]] || { echo "Not the shared test command: $line" >&2; return 1; }
    args=${line#"$base"}
    if [[ "$args" == " --no-run --timings" ]]; then
      targets lib bin test example bench
      continue
    fi
    if [[ "$args" == " --test $ui_suite -- --exact "* ]]; then
      tr ' ' '\n' <<< "${args#* --exact }" | sed 's/^/ui /'
      continue
    fi
    read -r -a words <<< "$args"
    kind=""
    for word in "${words[@]}"; do
      if [[ -n "$kind" ]]; then
        # A selected UI suite without test names runs, or builds, all of it.
        if [[ "$kind $word" == "test $ui_suite" ]]; then sed 's/^/ui /' <<< "$all_ui"; else echo "$kind $word"; fi
        kind=""
        continue
      fi
      case "$word" in
        --lib) targets lib ;;
        --bins) targets bin ;;
        --doc) echo doc ;;
        --test | --example | --bench) kind=${word#--} ;;
        --no-run | --timings) ;;
        *) echo "Unknown option $word in: $line" >&2; return 1 ;;
      esac
    done
  done
}

# Cargo's targets of the given kinds. `cargo test` runs those marked as tests and builds examples.
targets() {
  jq -r --arg ui "$ui_suite" --args '.packages[].targets[]
    | (if any(.kind[]; . == "lib" or endswith("lib") or . == "proc-macro") then "lib" else .kind[0] end) as $kind
    | select(IN($kind; $ARGS.positional[])) | select(.test or $kind == "example")
    | select($kind != "test" or .name != $ui) | "\($kind) \(.name)"' "$@" <<< "$metadata"
  if [[ " $* " == *" test "* ]]; then sed 's/^/ui /' <<< "$all_ui"; fi
}

# What `cargo test --workspace` runs.
expected() {
  jq -r --arg ui "$ui_suite" '.packages[].targets[]
    | (if any(.kind[]; . == "lib" or endswith("lib") or . == "proc-macro") then "lib" else .kind[0] end) as $kind
    | (select(.test and ($kind != "test" or .name != $ui)) | "\($kind) \(.name)"), (select(.doctest) | "doc")' <<< "$metadata" | sort -u
  sed 's/^/ui /' <<< "$all_ui"
}

check() {
  local platform=$1 matrix=$2 ran built wanted
  ran=$(commands tests "$platform" "$matrix" | selected | sort) || return 1
  wanted=$(expected | sort)
  if [[ "$ran" != "$wanted" ]]; then
    echo "$platform: the parts do not run each test once (< is missing, > is extra):" >&2
    diff <(echo "$wanted") <(echo "$ran") | grep '^[<>]' | cut -c 1-80 | head -5 >&2
    return 1
  fi
  built=$(commands build "$platform" "$matrix" | selected | sort -u) || return 1
  wanted=$({ targets example; expected | grep -v '^doc$'; } | sort -u)
  if [[ -n "$(comm -13 <(echo "$built") <(echo "$wanted"))" ]]; then
    echo "$platform: the parts do not build everything: $(comm -13 <(echo "$built") <(echo "$wanted") | cut -c 1-80 | head -5)" >&2
    return 1
  fi
}

for platform in linux windows macos; do
  matrix=$(parts "$platform")
  check "$platform" "$matrix" || fail "$platform: fix the parts in ci.yml or ci-test.sh"
  echo "$platform: $(paste -sd ',' - <<< "$matrix" | sed 's/,/, /g')"
done
for mode in build tests; do
  grep -Fq "bash .github/scripts/ci-test.sh $mode \"\$PART\" \"\$UI_TENTHS\"" .github/workflows/ci.yml || fail "ci.yml does not $mode the parts"
done

# Each gap below must be refused. The first ones change the matrix.
refuse() {
  local what=$1 errors
  shift
  if errors=$("$@" 2>&1); then fail "Accepted $what"; fi
  # A script error would also refuse everything, so insist on one of the reasons above.
  grep -Eq 'do not run each test once|do not build everything|Not the shared test command|Unknown option|not a share|^usage' <<< "$errors" ||
    fail "Refused $what for the wrong reason: $errors"
}
full=$'main\nui 1-10'
check linux "$full" || fail "Refused the simplest full set of parts"
check windows $'rest 1-2\nlib\nui-a 3-6\nui-b 7-10' || fail "Refused a full set of four parts"
refuse "no UI suite" check linux main
refuse "no library tests" check linux $'rest\nui 1-10'
refuse "only library tests" check linux $'lib\nui 1-10'
refuse "a missing tenth" check linux $'main 1-3\nui 5-10'
refuse "a tenth that runs twice" check linux $'main 1-3\nui 3-10'
refuse "a part that runs twice" check linux $'main\nmain\nui 1-10'
refuse "an unknown part" check linux $'main\nui 1-10\nextra'
refuse "a UI part without its share" check linux $'main\nui'

# These change what ci-test.sh runs: drop or alter one option of its commands.
altered() {
  local edit=$1
  (
    eval "real_$(declare -f commands)"
    commands() { real_commands "$@" | sed -E "$edit"; }
    check linux "$full"
  )
}
altered 's/^$//' || fail "The unaltered commands must pass"
refuse "no --bins" altered 's/ --bins//'
refuse "no --lib" altered 's/ --lib//'
refuse "no --doc" altered '/ --doc$/d'
refuse "one integration test less" altered 's/ --test icons_visual//'
refuse "a build without the examples" altered 's/ --no-run --timings/ --lib --bins&/'
refuse "other features" altered 's/ --workspace / -p notecraft /'
refuse "a filter on the test names" altered 's/ --lib/& -- --skip slow/'

# These add a target that ci-test.sh does not know about, or that cargo starts to run.
with_target() {
  (
    metadata=$(jq -c --argjson target "$1" '.packages[0].targets += [$target]' <<< "$metadata")
    if [[ -n "${2:-}" ]]; then other_suites() { printf '%s\n' "$known"; }; fi
    check linux "$full"
  )
}
known=$(other_suites)
for kind in test example bench; do
  target="{\"kind\":[\"$kind\"],\"name\":\"brand_new\",\"test\":true,\"doctest\":false}"
  with_target "$target" || fail "A new $kind target does not run"
  refuse "a tested $kind target that no part runs" with_target "$target" unknown
done

# Cargo finds integration tests by itself, but only in the packages of the workspace.
files=$(git ls-files | grep -E '^(apps|crates|tools|mobile-ui|xtask|android|docs/demo/scripts)(/[^/]+)?/tests/[^/]+\.rs$' | sed 's|.*/||; s|\.rs$||' | sort -u)
listed=$({ echo "$ui_suite"; sed -n 's/^--test=//p' <<< "$known"; } | sort -u)
[[ "$files" == "$listed" ]] || fail "Integration tests differ: $(diff <(echo "$files") <(echo "$listed") || true)"

# The two coverage tools write the last digit of a percentage differently (seen on Windows in the
# first run of the parts). Only a different count is a different report.
report() { # covered lines of the total, covered lines of one file, percentage of the total
  echo "{\"data\":[{\"totals\":{\"lines\":{\"count\":28370,\"covered\":$1,\"percent\":$3}},"
  echo "\"files\":[{\"filename\":\"a.rs\",\"summary\":{\"lines\":{\"count\":9,\"covered\":$2,\"percent\":1}}}]}]}"
}
same() {
  bash .github/scripts/coverage-parts.sh same <(report 10118 5 35.66443426154389) <(report "$@")
}
same 10118 5 35.664434261543889 || fail "Equal coverage reports count as different"
if same 10117 5 35.66443426154389; then fail "Another total in a coverage report counts as equal"; fi
if same 10118 4 35.66443426154389; then fail "Another file in a coverage report counts as equal"; fi

# A kept build of vendor/ must not hide a changed source, because it gives the sources an old date.
grep -q "shared-key: .*hashFiles('vendor/\*\*'" .github/workflows/ci.yml || fail "The hash of vendor/ is missing from the cache key"
vendored=$PWD/.github/scripts/vendored-build.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(
  cd "$work"
  commit() { git add vendor && git -c user.name=test -c user.email=test@localhost.invalid -c commit.gpgsign=false commit -qm "$1"; }
  built=target/llvm-cov-target/debug/build/dep
  mkdir -p vendor/dep "$built"
  touch -t 202101010000 old
  touch vendor/dep/Cargo.toml "$built/lib"
  git init -q .
  commit 'before'
  bash "$vendored" save
  rm -r "$built"
  bash "$vendored" restore
  [[ -f "$built/lib" && vendor/dep/Cargo.toml -ot old ]] || fail "The build of unchanged vendored crates did not come back"
  rm -r "$built"
  echo '# new' > vendor/dep/Cargo.toml
  commit 'after'
  bash "$vendored" restore
  [[ ! -e "$built" && vendor/dep/Cargo.toml -nt old ]] || fail "The build of other vendored sources came back"
)
echo 'CI test parts run every test of the workspace once.'
