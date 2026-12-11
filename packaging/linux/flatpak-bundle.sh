#!/usr/bin/env bash
# Repackage a NoteCraft Linux tarball as a single-file Flatpak bundle:
#
#   $DIST/notecraft-<version>-linux-<arch>.flatpak
#
# Usage: packaging/linux/flatpak-bundle.sh [--no-test] [--replace-installed] [TARBALL]
#
# Uses flatpak-builder when available, or falls back to native `flatpak build-init` +
# `flatpak build-finish` + `flatpak build-export` + `flatpak build-bundle`.
#
# The smoke test installs the bundle in the user installation, runs it and uninstalls it again. If NoteCraft is
# already installed there, the test is skipped, so a test build never replaces it; --replace-installed runs the test
# anyway and leaves the test build installed.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/linux"
VERSION="$(tr -d '\r' < "$ROOT/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' | head -n 1)"
[[ -n "$VERSION" ]] || { echo "could not read workspace package version from Cargo.toml" >&2; exit 1; }

APP_ID="com.alientechsoftware.notecraft"
FLATPAK_BRANCH="stable"
MANIFEST="$HERE/flatpak/$APP_ID.bundle.yml"
# One runtime for both build paths: the manifest's.
RUNTIME_VERSION="$(sed -n "s/^runtime-version: *['\"]\{0,1\}\([^'\"]*\)['\"]\{0,1\} *$/\1/p" "$MANIFEST")"
[[ -n "$RUNTIME_VERSION" ]] || { echo "could not read runtime-version from $MANIFEST" >&2; exit 1; }
FLATHUB="https://dl.flathub.org/repo/flathub.flatpakrepo"
DIST="${DIST:-$ROOT/dist/linux}"

TEST=1
REPLACE_INSTALLED=0
TARBALL=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-test) TEST=0; shift ;;
        --replace-installed) REPLACE_INSTALLED=1; shift ;;
        -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
        -*) echo "unknown argument: $1" >&2; exit 2 ;;
        *) TARBALL="$1"; shift ;;
    esac
done

ARCH="$(uname -m)"
case "$ARCH" in
    x86_64) ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) echo "unsupported architecture: $ARCH" >&2; exit 2 ;;
esac

BASENAME="notecraft-$VERSION-linux-$ARCH"
TARBALL="${TARBALL:-$DIST/$BASENAME.tar.gz}"
[[ -f "$TARBALL" ]] || { echo "error: $TARBALL not found (run packaging/linux/package.sh --formats tar first)" >&2; exit 1; }
command -v flatpak >/dev/null 2>&1 || { echo "error: flatpak not found" >&2; exit 1; }

echo "==> NoteCraft $VERSION Flatpak bundle for $ARCH from $(basename "$TARBALL")"
mkdir -p "$DIST"

WORK="${WORK:-${CARGO_TARGET_DIR:-$ROOT/target}/flatpak-bundle}"
rm -rf "$WORK"
mkdir -p "$WORK/stage"
tar -xzf "$TARBALL" -C "$WORK/stage" --strip-components=1
[[ -x "$WORK/stage/bin/notecraft" ]] || { echo "error: $TARBALL has no bin/notecraft" >&2; exit 1; }
cp "$MANIFEST" "$WORK/$APP_ID.yml"

flatpak remote-add --user --if-not-exists flathub "$FLATHUB"

if command -v flatpak-builder >/dev/null 2>&1; then
    flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean \
        --default-branch="$FLATPAK_BRANCH" --repo="$WORK/repo" --state-dir="$WORK/state" \
        "$WORK/build" "$WORK/$APP_ID.yml"
else
    echo "==> flatpak-builder not found; building Flatpak directory & OSTree repo natively via flatpak"
    command -v ostree >/dev/null 2>&1 || { echo "error: native Flatpak build requires ostree" >&2; exit 1; }
    flatpak install --user -y --noninteractive flathub "org.freedesktop.Platform//$RUNTIME_VERSION"
    BUILD_DIR="$WORK/build"
    rm -rf "$BUILD_DIR"
    flatpak build-init "$BUILD_DIR" "$APP_ID" org.freedesktop.Platform org.freedesktop.Platform "$RUNTIME_VERSION"
    install -Dm755 "$WORK/stage/bin/notecraft" "$BUILD_DIR/files/bin/notecraft"
    install -Dm644 "$WORK/stage/share/applications/$APP_ID.desktop" "$BUILD_DIR/files/share/applications/$APP_ID.desktop"
    install -Dm644 "$WORK/stage/share/metainfo/$APP_ID.metainfo.xml" "$BUILD_DIR/files/share/metainfo/$APP_ID.metainfo.xml"
    mkdir -p "$BUILD_DIR/files/share/icons" "$BUILD_DIR/files/share/doc" "$BUILD_DIR/files/share/notecraft"
    cp -R "$WORK/stage/share/icons/hicolor" "$BUILD_DIR/files/share/icons/"
    cp -R "$WORK/stage/share/doc/notecraft" "$BUILD_DIR/files/share/doc/"
    cp -R "$WORK/stage/share/notecraft/demo" "$BUILD_DIR/files/share/notecraft/"
    cp -R "$WORK/stage/share/notecraft/voice" "$BUILD_DIR/files/share/notecraft/"

    flatpak build-finish "$BUILD_DIR" \
        --command=notecraft \
        --socket=wayland \
        --socket=fallback-x11 \
        --socket=pulseaudio \
        --share=ipc \
        --device=dri \
        --filesystem=xdg-documents

    ostree init --mode=archive --repo="$WORK/repo"
    ostree config --repo="$WORK/repo" set core.min-free-space-percent 0
    flatpak build-export "$WORK/repo" "$BUILD_DIR" "$FLATPAK_BRANCH"
fi

OUT="$DIST/$BASENAME.flatpak"
flatpak build-bundle --runtime-repo="$FLATHUB" "$WORK/repo" "$OUT" "$APP_ID" "$FLATPAK_BRANCH"
echo "wrote $OUT"

if [ "$TEST" = 1 ]; then
    if flatpak info --user "$APP_ID" >/dev/null 2>&1 && [ "$REPLACE_INSTALLED" = 0 ]; then
        echo "==> $APP_ID is already installed for this user; skipping the smoke test (--replace-installed runs it)"
    else
        if ! flatpak info --user "$APP_ID" >/dev/null 2>&1; then
            # Installed only for the test: removed again however the test ends.
            trap 'flatpak uninstall --user -y --noninteractive "$APP_ID" >/dev/null 2>&1 || true' EXIT
        fi
        flatpak install --user -y --noninteractive --reinstall "$OUT"
        flatpak info --user "$APP_ID"
        flatpak run --command=notecraft "$APP_ID" --version
    fi
fi
echo "==> done"
ls -lh "$OUT"
