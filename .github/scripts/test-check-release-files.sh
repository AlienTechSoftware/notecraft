#!/usr/bin/env bash
set -euo pipefail

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

check() {
  bash .github/scripts/check-release-files.sh "$@"
}

# An Android-only Packaging run downloads as one subfolder holding the APK.
mkdir -p "$work/android-only/notecraft-android-arm64"
touch "$work/android-only/notecraft-android-arm64/notecraft-0.0.41-android-arm64.apk"
if check "$work/android-only" 0.0.41 >/dev/null 2>&1; then
  echo 'An APK-only folder passed the release file check' >&2
  exit 1
fi

# A full Packaging run, one subfolder per artifact, passes without the web zip.
full="$work/full"
for name in \
  notecraft-windows-x64/notecraft-0.0.41-windows-x64.msi \
  notecraft-windows-x64/notecraft-0.0.41-windows-x64-portable.zip \
  notecraft-linux-x86_64/notecraft-0.0.41-linux-x86_64.tar.gz \
  notecraft-linux-x86_64/notecraft-0.0.41-linux-x86_64.AppImage \
  notecraft-linux-x86_64/notecraft-0.0.41-linux-x86_64.AppImage.zsync \
  notecraft-linux-x86_64-deb/notecraft-0.0.41-linux-x86_64.deb \
  notecraft-linux-x86_64-rpm/notecraft-0.0.41-linux-x86_64.rpm \
  notecraft-linux-aarch64/notecraft-0.0.41-linux-aarch64.tar.gz \
  notecraft-linux-aarch64/notecraft-0.0.41-linux-aarch64.AppImage \
  notecraft-linux-aarch64/notecraft-0.0.41-linux-aarch64.AppImage.zsync \
  notecraft-linux-aarch64-deb/notecraft-0.0.41-linux-aarch64.deb \
  notecraft-linux-aarch64-rpm/notecraft-0.0.41-linux-aarch64.rpm \
  notecraft-linux-x86_64-flatpak/notecraft-0.0.41-linux-x86_64.flatpak \
  notecraft-linux-aarch64-flatpak/notecraft-0.0.41-linux-aarch64.flatpak \
  notecraft-linux-x86_64-arch/notecraft-0.0.41-linux-x86_64.pkg.tar.zst \
  notecraft-linux-aarch64-arch/notecraft-0.0.41-linux-aarch64.pkg.tar.zst \
  notecraft-macos-aarch64/notecraft-0.0.41-macos-aarch64.dmg \
  notecraft-macos-x86_64/notecraft-0.0.41-macos-x86_64.dmg \
  notecraft-macos-aarch64/notecraft-0.0.41-macos-aarch64.zip \
  notecraft-macos-x86_64/notecraft-0.0.41-macos-x86_64.zip \
  notecraft-android-arm64/notecraft-0.0.41-android-arm64.apk; do
  mkdir -p "$full/$(dirname "$name")"
  touch "$full/$name"
done
check "$full" 0.0.41 >/dev/null

# The nightly also requires the website zip, at the version being released.
if check "$full" 0.0.41 --include-web >/dev/null 2>&1; then
  echo 'A folder with no web zip passed the nightly release file check' >&2
  exit 1
fi
touch "$full/notecraft-web-0.0.41.zip"
check "$full" 0.0.41 --include-web >/dev/null
if check "$full" 0.0.42 --include-web >/dev/null 2>&1; then
  echo 'A web zip for another version passed the nightly release file check' >&2
  exit 1
fi

echo 'Release file check passed.'
