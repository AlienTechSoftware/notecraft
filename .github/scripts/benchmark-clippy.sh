#!/usr/bin/env bash
set -euo pipefail

scope=${1-}
first=${2-}
case "$scope" in
  workspace) lint=(--workspace) ;;
  voice)
    lint=(-p craft-voice-core -p craft-voice-runtime -p notecraft-ui-egui -p notecraft
      --features craft-voice-runtime/microphone,notecraft/voice)
    ;;
  *) echo "Expected workspace or voice" >&2; exit 2 ;;
esac
case "$first" in
  cargo) engines=(cargo forge) ;;
  forge) engines=(forge cargo) ;;
  *) echo "Expected cargo or forge as the first tool" >&2; exit 2 ;;
esac

mkdir -p target
bench_dir=$(mktemp -d target/clippy-bench.XXXXXX)
store="$(pwd -P)/$bench_dir/store"
if command -v cygpath >/dev/null 2>&1; then
  store=$(cygpath -w "$store")
fi
export FORGE_STORE="$store"
export CARGO_NET_OFFLINE=true
export LC_ALL=C
TIMEFORMAT='%3R'

{
  printf '## Clippy benchmark (%s)\n\n' "$scope"
  printf '%s\n\n' "Cold passes start with empty build caches. Warm passes reuse each tool's output with the same sources."
  printf '| Cache | Pass | Tool | Wall seconds | Exit code |\n'
  printf '| --- | ---: | --- | ---: | ---: |\n'
} >> "$GITHUB_STEP_SUMMARY"

run_sample() {
  local cache=$1 pass=$2 engine=$3 elapsed status=0
  local log="$bench_dir/$engine-$cache-$pass.log"
  local timing="$bench_dir/$engine-$cache-$pass.time"
  printf '\n%s Clippy, %s pass %s\n' "$engine" "$cache" "$pass"
  { time CARGO_TARGET_DIR="$bench_dir/$engine" "$engine" clippy "${lint[@]}" \
      --all-targets --locked -- -D warnings > "$log" 2>&1; } 2> "$timing" || status=$?
  cat "$log"
  elapsed=$(< "$timing")
  printf 'CLIPPY_BENCH\t%s\t%s\t%s\t%s\t%s\n' "$cache" "$pass" "$engine" "$elapsed" "$status"
  printf '| %s | %s | %s | %s | %s |\n' "$cache" "$pass" "$engine" "$elapsed" "$status" >> "$GITHUB_STEP_SUMMARY"
  return "$status"
}

# Match the runner and dependency sources, using a new output tree for each tool.
for engine in "${engines[@]}"; do
  run_sample cold 1 "$engine"
done
for pass in 1 2 3; do
  engines=("${engines[1]}" "${engines[0]}")
  for engine in "${engines[@]}"; do
    run_sample warm "$pass" "$engine"
  done
done
