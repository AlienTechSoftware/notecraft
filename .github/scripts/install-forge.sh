#!/usr/bin/env bash
# Installs the pinned Forge release (https://github.com/0xtlt/forge) for this runner: the `forge`
# wrapper around Cargo and its rustc codegen backend, which compiles without LLVM. The archive's
# SHA-256 is checked against the value pinned here, as install-coverage-tool.sh does for
# cargo-llvm-cov. Forge's backend for stable 1.100.1 matches rust-toolchain.toml.
set -euo pipefail

version=v0.2.0
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    target=x86_64-unknown-linux-gnu
    sha256=d7393143ce863f1f8987c6c6735146918d42846a2f5b22df7fa3643b02dabcd1
    ;;
  Darwin-arm64)
    target=aarch64-apple-darwin
    sha256=fbf9df2e8b109f3241b2130adabb8c2313338194b38fccd4c4a3cb4fab2fefa0
    ;;
  MINGW*-x86_64 | MSYS*-x86_64)
    # Experimental upstream: FORGE_EXPERIMENTAL_WINDOWS=1 must be set wherever forge runs.
    target=x86_64-pc-windows-msvc
    sha256=862892ffd862edc5d5d81eb24db211d0ed3e0c2a3624c73011212e1c8d59151c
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

# The release's installer adds llvm-tools for stable toolchains; Forge links with its rust-lld.
rustup component add llvm-tools

export FORGE_HOME="$forge_home"
export PATH="$forge_home/bin:$PATH"
forge setup
forge doctor
# Later steps on Windows read these as Windows paths.
exported_home=$forge_home
if command -v cygpath >/dev/null 2>&1; then exported_home=$(cygpath -w "$forge_home"); fi
echo "$exported_home/bin" >> "$GITHUB_PATH"
echo "FORGE_HOME=$exported_home" >> "$GITHUB_ENV"
forge --forge-version
