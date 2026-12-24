#!/usr/bin/env bash
# Join the coverage of a platform's test parts into the report one full run would give.
#
#   pack            on the runner that ran a part: leave its data in target/coverage-part
#   merge PLATFORM  on Linux: join the parts under coverage-parts/ into
#                   coverage/PLATFORM/coverage-summary.json
#   same A B        succeed if two reports have the same counts (for test-ci-parts.sh)
#
# A report needs the counters and the coverage maps inside the test programs. The programs take
# gigabytes. `llvm-cov convert-for-testing` keeps only the sections llvm-cov reads, from Linux,
# Windows and macOS programs alike. pack proves the small files are enough: they must give the
# report cargo-llvm-cov writes from the programs themselves, file by file.
set -euo pipefail

# The files cargo-llvm-cov leaves out by default, and xtask, in a form that does not depend on
# the runner's folders. Windows names use backslashes.
s='[/\\]'
ignored="(^|$s)xtask$s"
ignored+="|${s}rustc$s([0-9a-f]+|[0-9]+\.[0-9]+\.[0-9]+)$s"
ignored+="|$s(tests|examples|benches)$s|$s(tests|[0-9a-zA-Z_-]+[_-]tests)\.rs\$"
ignored+="|${s}target${s}llvm-cov-target$s|$s\.cargo$s(registry|git)$s|${s}toolchains$s"

llvm=$(rustc --print target-libdir)/../bin
llvm=${llvm//\\//}
# Git Bash on Windows rewrites arguments that look like paths. The patterns above do.
export MSYS2_ARG_CONV_EXCL='*'

summary() {
  local profile=$1 map maps=()
  shift
  for map in "$@"; do maps+=(-object "$map"); done
  "$llvm/llvm-cov" export -summary-only -instr-profile="$profile" -ignore-filename-regex="$ignored" "${maps[@]}"
}

# True if two reports count the same in every total and every file. The percentages follow from the
# counts and are left out: cargo-llvm-cov and llvm-cov write the last digit differently, and jq
# compares numbers as they are written.
same_report() {
  jq -en --slurpfile a "$1" --slurpfile b "$2" '
    [$a, $b | .[0].data[0] | {totals, files: (.files | sort_by(.filename))} | del(.. | .percent?)]
    | .[0].totals != null and .[0] == .[1]' > /dev/null
}

# The counts of a report, one file per line, to show where two reports differ.
counts() {
  jq -c '.data[0].files | sort_by(.filename)[] | del(.. | .percent?)' "$1"
}

pack() {
  local out=target/coverage-part native=target/coverage-native.json small=target/coverage-small.json program count=0
  rm -rf "$out"
  mkdir -p "$out/maps"
  while IFS= read -r program; do
    # This fails for a program without coverage maps, such as a dependency's procedural macro.
    if "$llvm/llvm-cov" convert-for-testing "$program" -o "$out/maps/$count.covmapping" 2> /dev/null; then
      count=$((count + 1))
    fi
  done < <(find target/llvm-cov-target/debug/build -path '*/out/*' -type f ! -name 'build_script_build*' \( -name '*.exe' -o -name '*.dll' -o -perm -u+x \))
  echo "Coverage maps from $count programs"
  # The standalone report command filters file names, not Cargo packages.
  cargo llvm-cov report --ignore-filename-regex '(^|[/\\])xtask[/\\]' --json --summary-only --output-path "$native"
  cp target/llvm-cov-target/*.profdata "$out/part.profdata"
  summary "$out/part.profdata" "$out"/maps/*.covmapping > "$small"
  if ! same_report "$native" "$small"; then
    echo "::error title=Coverage data differs::The packed coverage maps do not give the report of the test programs."
    jq -c '.data[0].totals' "$native" "$small"
    diff <(counts "$native") <(counts "$small") | head -n 40 || true
    return 1
  fi
}

merge() {
  local platform=$1 part folder profiles=() maps=() out=coverage/$1
  for part in $(bash .github/scripts/ci-test.sh parts "$platform" | cut -d ' ' -f 1); do
    folder=coverage-parts/coverage-part-$platform-$part
    if [[ ! -s "$folder/part.profdata" ]]; then
      echo "::error title=Coverage unavailable on $platform::The $part part of build/test ($platform) uploaded no coverage data."
      return 1
    fi
    profiles+=("$folder/part.profdata")
    maps+=("$folder"/maps/*.covmapping)
  done
  (( ${#profiles[@]} )) || return 1
  mkdir -p "$out"
  "$llvm/llvm-profdata" merge -sparse -o "$out/all.profdata" "${profiles[@]}"
  summary "$out/all.profdata" "${maps[@]}" > "$out/report.json"
  mv "$out/report.json" "$out/coverage-summary.json"
}

case "${1:-}" in
  pack) pack ;;
  merge) merge "$2" ;;
  same) same_report "$2" "$3" ;;
  *)
    echo "usage: bash .github/scripts/coverage-parts.sh pack | merge PLATFORM | same A B" >&2
    exit 2
    ;;
esac
