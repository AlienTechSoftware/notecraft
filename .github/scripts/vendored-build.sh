#!/usr/bin/env bash
# Keep the build of vendor/ in the instrumented cache.
#
#   restore  after the cache is restored: put the build back
#   save     on main, before the cache is saved: set the build aside
#
# rust-cache drops every package inside the checkout from the target folder, and a new checkout makes
# every source file newer than its build. So each run compiled vendor/ again, and then egui and all
# that depends on it, although neither had changed.
set -euo pipefail
build=target/llvm-cov-target/debug/build
kept=target/vendored-build

case "${1:-}" in
  restore)
    if [[ -d "$kept" ]]; then
      mkdir -p "$build"
      cp -a "$kept/." "$build/"
    elif [[ "${EXACT_CACHE_HIT:-}" == true ]]; then
      echo "::warning title=No vendored build in the cache::Every run compiles vendor/ and egui again. Delete this platform's coverage-v3 cache, and the next run on main saves a new one."
    fi
    # Cargo compares dates, so give the sources a fixed old one. This cannot hide a change: the
    # hash of vendor/ is part of the cache key, so a restored build always read these very files.
    find vendor -type f -exec touch -t 202001010000 {} +
    ;;
  save)
    rm -rf "$kept"
    mkdir -p "$kept"
    for manifest in vendor/*/Cargo.toml; do
      name=$(basename "$(dirname "$manifest")")
      # A platform need not use every vendored crate.
      if [[ -d "$build/$name" ]]; then cp -a "$build/$name" "$kept/"; else echo "$name was not built"; fi
    done
    ;;
  *)
    echo "usage: bash .github/scripts/vendored-build.sh restore|save" >&2
    exit 2
    ;;
esac
