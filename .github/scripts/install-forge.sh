#!/usr/bin/env bash
# Install the checksum-pinned Forge CI release. Its stable backend matches rust-toolchain.toml.
set -euo pipefail

version=v0.2.1
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    target=x86_64-unknown-linux-gnu
    sha256=c0ef07cbb359d02af875eb5a8d3506b49740d61c0268fc78add5ac572efb0c6d
    ;;
  Darwin-arm64)
    target=aarch64-apple-darwin
    sha256=cf33eab8d4299fc9529e4c20165ac5b6ed4c8d30de25bd7bf536dbe3be1e2938
    ;;
  MINGW*-x86_64 | MSYS*-x86_64)
    target=x86_64-pc-windows-msvc
    sha256=5558951c47c480672b640c3323303649d328c09ca9d4ab81ceba22870834102a
    ;;
  *)
    echo "::error::Forge $version has no prebuilt release for $(uname -s)-$(uname -m)"
    exit 1
    ;;
esac

archive=$(mktemp)
trap 'rm -f "$archive"' EXIT
curl --fail --silent --show-error --location --retry 3 \
  "https://github.com/0xtlt/forge/releases/download/$version/forge-$version-$target.tar.gz" \
  --output "$archive"
actual=$(openssl dgst -sha256 -r "$archive" | cut -d ' ' -f 1)
if [[ "$actual" != "$sha256" ]]; then
  echo "::error::forge-$version-$target.tar.gz has SHA-256 $actual, expected $sha256"
  exit 1
fi

forge_home="$HOME/.forge"
mkdir -p "$forge_home"
tar -xzf "$archive" -C "$forge_home"

# Forge links with rust-lld from the stable toolchain's LLVM tools.
rustup component add llvm-tools

export FORGE_HOME="$forge_home"
export PATH="$forge_home/bin:$PATH"
forge setup
forge doctor
forge --forge-version

# GitHub Actions reads native paths from these files on Windows.
forge_bin="$forge_home/bin"
if command -v cygpath >/dev/null 2>&1; then
  forge_home=$(cygpath -w "$forge_home")
  forge_bin=$(cygpath -w "$forge_bin")
fi
printf '%s\n' "$forge_bin" >> "$GITHUB_PATH"
printf 'FORGE_HOME=%s\n' "$forge_home" >> "$GITHUB_ENV"\n