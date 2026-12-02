#!/usr/bin/env bash
# Prepares a GitHub-hosted Ubuntu runner for the Android build: JDK 21, the SDK packages the
# build uses, the Rust target for the pinned toolchain and cargo-ndk. The runner image already
# has the Android command-line tools under ANDROID_HOME. A developer machine uses
# SKILLS/nc-devx/scripts/setup.android.sh instead.
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
: "${GITHUB_ENV:?this script is for GitHub Actions runners}"
: "${ANDROID_HOME:?the runner has no ANDROID_HOME}"

# Retry downloads three times after the first failure, then preserve the last exit status.
retry_download() {
  local delay status
  for delay in 5 10 20; do
    if "$@"; then
      return 0
    else
      status=$?
    fi
    printf 'Download command %s failed (exit %s); retrying in %s seconds.\n' "$1" "$status" "$delay" >&2
    sleep "$delay"
  done
  "$@"
}

NDK_VERSION="27.2.12479018"
export JAVA_HOME="${JAVA_HOME_21_X64:-$JAVA_HOME}"
echo "JAVA_HOME=$JAVA_HOME" >> "$GITHUB_ENV"
sdkmanager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
find_missing_sdk_packages() {
  packages=()
  [[ -f "$ANDROID_HOME/platforms/android-35/android.jar" ]] || packages+=("platforms;android-35")
  [[ -x "$ANDROID_HOME/build-tools/35.0.0/aapt2" ]] || packages+=("build-tools;35.0.0")
  [[ -x "$ANDROID_HOME/ndk/$NDK_VERSION/ndk-build" ]] || packages+=("ndk;$NDK_VERSION")
}

install_sdk_packages() {
  find_missing_sdk_packages
  if (( ! ${#packages[@]} )); then
    return 0
  fi
  printf 'Installing Android SDK packages: %s\n' "${packages[*]}"
  timeout --kill-after=20s 12m "$sdkmanager" --install "${packages[@]}" || return "$?"
  find_missing_sdk_packages
  if (( ${#packages[@]} )); then
    printf 'Android SDK packages still missing after sdkmanager ran: %s\n' "${packages[*]}" >&2
    return 1
  fi
}

find_missing_sdk_packages
if (( ${#packages[@]} )); then
  (yes || true) | timeout --kill-after=20s 5m "$sdkmanager" --licenses > /dev/null
  retry_download install_sdk_packages
else
  echo "The requested SDK and NDK packages are already installed."
fi
echo "ANDROID_NDK_HOME=$ANDROID_HOME/ndk/$NDK_VERSION" >> "$GITHUB_ENV"

retry_download rustup install
retry_download rustup target add aarch64-linux-android
if [[ "$(cargo ndk --version 2>/dev/null || true)" != "cargo-ndk 4.1.2" ]]; then
  CARGO_NET_RETRY=3 cargo install cargo-ndk --version 4.1.2 --locked --force
fi
cargo ndk --version
