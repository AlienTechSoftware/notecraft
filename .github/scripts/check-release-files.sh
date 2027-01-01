#!/usr/bin/env bash
# Check that a folder of Packaging artifacts holds every file a release needs.
#
# Usage: check-release-files.sh <folder> <version> [--include-web]
#
# The nightly gathers the website zip beside the Packaging artifacts, so it
# passes --include-web. The manual Release workflow downloads Packaging
# artifacts only and does not. An Android-only Packaging run holds just the
# APK, so it fails this check instead of drafting a one-file release.
set -euo pipefail

folder=$1
version=$2
include_web=${3:-}

if [[ ! -d $folder ]]; then
  echo "::error::$folder is not a folder of release files"
  exit 1
fi

# File name endings, one per required release file. Names carry the version
# before the ending, for example notecraft-0.0.41-windows-x64.msi.
required=(
  windows-x64.msi
  windows-x64-portable.zip
  linux-x86_64.tar.gz
  linux-x86_64.AppImage
  linux-x86_64.AppImage.zsync
  linux-x86_64.deb
  linux-x86_64.rpm
  linux-aarch64.tar.gz
  linux-aarch64.AppImage
  linux-aarch64.AppImage.zsync
  linux-aarch64.deb
  linux-aarch64.rpm
  linux-x86_64.flatpak
  linux-aarch64.flatpak
  linux-x86_64.pkg.tar.zst
  linux-aarch64.pkg.tar.zst
  macos-aarch64.dmg
  macos-x86_64.dmg
  macos-aarch64.zip
  macos-x86_64.zip
  android-arm64.apk
)
if [[ $include_web == --include-web ]]; then
  required+=("web-$version.zip")
elif [[ -n $include_web ]]; then
  echo "::error::unknown option $include_web (expected --include-web or nothing)"
  exit 1
fi

# Artifacts download into one subfolder each, so look at every depth and
# compare file names only.
names=$(find "$folder" -type f -printf '%f\n')

missing=0
for want in "${required[@]}"; do
  if ! grep -q -- "$want\$" <<<"$names"; then
    echo "::error::no *$want in the release files under $folder"
    missing=1
  fi
done
if [[ $missing -ne 0 ]]; then
  echo "::error::the release files are incomplete; an Android-only Packaging run cannot be released"
  exit 1
fi
echo "All ${#required[@]} required release files are present under $folder."
