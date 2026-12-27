#!/usr/bin/env bash
# Build and package NoteCraft for FreeBSD:
#
#   $DIST/notecraft-<version>-freebsd-<arch>.tar.gz   a /usr/local-style tree:
#       notecraft-<version>-freebsd-<arch>/{bin, share/applications, share/icons,
#       share/metainfo, share/doc/notecraft, share/notecraft/demo}
#
# Install by copying the tree's contents into /usr/local, e.g.:
#   tar -xzf notecraft-*-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
#
# Usage: packaging/freebsd/package.sh [--skip-build]
#
# Needs: bash, cargo, CMake 3.20+, and desktop/graphics libraries. FreeBSD's install(1) has no -D,
# so directories are created first.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# The shared assets checkout (cargo xtask assets-fetch); NOTECRAFT_ASSETS points at another one.
ASSETS="${NOTECRAFT_ASSETS:-$ROOT/.notecraft-assets}"
LINUX="$ROOT/packaging/linux"
APP_ID="com.alientechsoftware.notecraft"
VERSION="$(tr -d '\r' < "$ROOT/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' | head -n 1)"
[[ -n "$VERSION" ]] || { echo "could not read workspace package version from Cargo.toml" >&2; exit 1; }

SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-build) SKIP_BUILD=1; shift ;;
        -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

# FreeBSD calls x86_64 "amd64"; release filenames use the Rust/Linux spelling.
case "$(uname -m)" in
    amd64|x86_64) ARCH=x86_64 ;;
    arm64|aarch64) ARCH=aarch64 ;;
    *) echo "unsupported FreeBSD architecture: $(uname -m)" >&2; exit 2 ;;
esac

DIST="${DIST:-$ROOT/dist/freebsd}"
WORK="${CARGO_TARGET_DIR:-$ROOT/target}/freebsd-package"
BASENAME="notecraft-$VERSION-freebsd-$ARCH"
STAGE="$WORK/$BASENAME"

echo "==> NoteCraft $VERSION for FreeBSD $ARCH"
mkdir -p "$DIST"
rm -rf "$WORK"

if [ "$SKIP_BUILD" = 0 ]; then
    (cd "$ROOT" && cargo build --release --locked -p notecraft)
fi

BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/notecraft"
[ -x "$BIN" ] || { echo "release binary not found: $BIN" >&2; exit 1; }

mkdir -p \
    "$STAGE/bin" \
    "$STAGE/share/applications" \
    "$STAGE/share/metainfo" \
    "$STAGE/share/doc/notecraft" \
    "$STAGE/share/notecraft/demo/welcome-to-notecraft"

install -m 755 "$BIN" "$STAGE/bin/notecraft"
VOICE_STAGE="$STAGE/share/notecraft/voice"
cmake "-DBIN_DIR=$VOICE_STAGE" "-DMODEL_DIR=$VOICE_STAGE" \
    "-DWORK_DIR=${CARGO_TARGET_DIR:-$ROOT/target}/transcription-package" -P "$ROOT/packaging/stage-transcription.cmake"
strip "$STAGE/bin/notecraft" 2>/dev/null || true
install -m 644 "$LINUX/$APP_ID.desktop" "$STAGE/share/applications/$APP_ID.desktop"
install -m 644 "$LINUX/$APP_ID.metainfo.xml" "$STAGE/share/metainfo/$APP_ID.metainfo.xml"

for size in 32 64 128 256 512; do
    mkdir -p "$STAGE/share/icons/hicolor/${size}x${size}/apps"
    install -m 644 "$ASSETS/shared/brand/notecraft-$size.png" \
        "$STAGE/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
done

install -m 644 "$ROOT/LICENSE-MIT" "$STAGE/share/doc/notecraft/LICENSE-MIT"
install -m 644 "$ROOT/LICENSE-APACHE" "$STAGE/share/doc/notecraft/LICENSE-APACHE"
install -m 644 "$ROOT/NOTICE" "$STAGE/share/doc/notecraft/NOTICE"
bash "$ROOT/packaging/stage-licences.sh" "$ROOT" "$STAGE/share/doc/notecraft/licenses"

DEMO_SOURCE="$ROOT/docs/demo/DemoNotebook"
DEMO_DEST="$STAGE/share/notecraft/demo/welcome-to-notecraft"
for path in html/_node.toml html/00-start/welcome/index.html cmgfm/_node.toml cmgfm/00-start/welcome/index.md; do
    [ -f "$DEMO_SOURCE/$path" ] || { echo "required demo file missing: $path" >&2; exit 1; }
done
cp -R "$DEMO_SOURCE/." "$DEMO_DEST/"

tar -C "$WORK" -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
echo "wrote $DIST/$BASENAME.tar.gz"

"$STAGE/bin/notecraft" --version
echo "==> done: $DIST"
