#!/usr/bin/env bash
# CI supplies the pinned cargo-llvm-cov archive and checksum for this runner.
set -euo pipefail

archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl --fail --silent --show-error --location --retry 3 \
  "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v$NC_LLVM_COV_VERSION/$COV_ARCHIVE" \
  --output "$archive"
actual=$(openssl dgst -sha256 -r "$archive" | cut -d ' ' -f 1)
[[ "$actual" == "$COV_SHA256" ]]
bin_dir="${CARGO_HOME:-$HOME/.cargo}/bin"
mkdir -p "$bin_dir"
tar -xzf "$archive" -C "$bin_dir" "$COV_BINARY"
[[ "$(cargo llvm-cov --version)" == "cargo-llvm-cov $NC_LLVM_COV_VERSION" ]]
