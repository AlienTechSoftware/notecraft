#!/usr/bin/env bash
# Smoke-test Linux package staging and both generated Welcome notebook formats.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
VERSION="$(tr -d '\r' < "$ROOT/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' | head -n 1)"
[[ -n "$VERSION" ]] || { echo "could not read workspace package version from Cargo.toml" >&2; exit 1; }
DIST="$(mktemp -d)"
trap 'rm -rf "$DIST"' EXIT

for script in packaging/linux/package.sh packaging/linux/flatpak-bundle.sh packaging/linux/AppRun packaging/freebsd/package.sh; do
    bash -n "$ROOT/$script"
done
DIST="$DIST" "$ROOT/packaging/linux/package.sh" --formats tar
ARCH="$(uname -m)"
[ "$ARCH" = x86_64 ] && ARCH=x86_64
[ "$ARCH" = aarch64 ] || [ "$ARCH" = x86_64 ] || { echo "unsupported test architecture: $ARCH" >&2; exit 2; }
ARCHIVE="$DIST/notecraft-$VERSION-linux-$ARCH.tar.gz"
[ -s "$ARCHIVE" ] || { echo "missing package: $ARCHIVE" >&2; exit 1; }
tar -tzf "$ARCHIVE" | grep -Fx "notecraft-$VERSION-linux-$ARCH/bin/notecraft" >/dev/null
tar -tzf "$ARCHIVE" | grep -Fx "notecraft-$VERSION-linux-$ARCH/bin/notecraft-cli" >/dev/null
# The packages build the app with the voice feature, so the microphone code and ALSA are in.
APP_DIR="$(mktemp -d "$DIST/app.XXXXXX")"
tar -C "$APP_DIR" -xzf "$ARCHIVE" "notecraft-$VERSION-linux-$ARCH/bin/notecraft"
ldd "$APP_DIR/notecraft-$VERSION-linux-$ARCH/bin/notecraft" | grep -F "libasound.so" >/dev/null || {
    echo "packaged notecraft is missing ALSA: it was built without the voice feature" >&2
    exit 1
}
rm -rf "$APP_DIR"
# The MCP server ships in the CLI. Start it from the extracted archive and check the initialize reply.
MCP_DIR="$(mktemp -d "$DIST/mcp.XXXXXX")"
tar -C "$MCP_DIR" -xzf "$ARCHIVE" "notecraft-$VERSION-linux-$ARCH/bin/notecraft-cli"
if ! MCP_REPLY="$(printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' \
    | NOTECRAFT_SETTINGS="$MCP_DIR/settings.toml" "$MCP_DIR/notecraft-$VERSION-linux-$ARCH/bin/notecraft-cli" mcp --notebooks "$MCP_DIR")"; then
    echo "notecraft-cli mcp failed to start or handle initialize" >&2
    exit 1
fi
rm -rf "$MCP_DIR"
grep -F '"protocolVersion":"2025-06-18"' <<<"$MCP_REPLY" >/dev/null || { echo "notecraft-cli mcp did not answer initialize: $MCP_REPLY" >&2; exit 1; }
# AppRun starts the program the AppImage was called as (issue #1274). The AppImage runtime gives
# that name in ARGV0: a link named notecraft-cli runs the tool, and any other name the window.
APPDIR="$(mktemp -d "$DIST/appdir.XXXXXX")"
tar -C "$APPDIR" -xzf "$ARCHIVE" "notecraft-$VERSION-linux-$ARCH/bin"
mv "$APPDIR/notecraft-$VERSION-linux-$ARCH" "$APPDIR/usr"
install -Dm755 "$ROOT/packaging/linux/AppRun" "$APPDIR/AppRun"
check_apprun() {
    local want="$1 $VERSION" got
    got="$("${@:2}" "$APPDIR/AppRun" --version)"
    [ "$got" = "$want" ] || { echo "AppRun (${*:2}) answered '$got', expected '$want'" >&2; exit 1; }
}
check_apprun notecraft env -u ARGV0
check_apprun notecraft env ARGV0="./notecraft-$VERSION-linux-$ARCH.AppImage"
check_apprun notecraft env ARGV0="/opt/notecraft-cli/NoteCraft.AppImage"
check_apprun notecraft-cli env ARGV0=notecraft-cli
check_apprun notecraft-cli env ARGV0=/home/me/.local/bin/notecraft-cli
rm -rf "$APPDIR"
tar -tzf "$ARCHIVE" | grep -Fx "notecraft-$VERSION-linux-$ARCH/share/metainfo/com.alientechsoftware.notecraft.metainfo.xml" >/dev/null
for path in \
    "share/notecraft/voice/whisper-cli" \
    "share/notecraft/voice/ggml-base-q5_1.bin" \
    "share/notecraft/voice/LICENSE-whisper.cpp" \
    "share/notecraft/voice/LICENSE-Whisper-model" \
    "share/doc/notecraft/licenses/pt_BR.LICENSE.txt" \
    "share/notecraft/demo/welcome-to-notecraft/html/_node.toml" \
    "share/notecraft/demo/welcome-to-notecraft/html/00-start/welcome/index.html" \
    "share/notecraft/demo/welcome-to-notecraft/cmgfm/_node.toml" \
    "share/notecraft/demo/welcome-to-notecraft/cmgfm/00-start/welcome/index.md"; do
    tar -tzf "$ARCHIVE" | grep -Fx "notecraft-$VERSION-linux-$ARCH/$path" >/dev/null
done
for format in html cmgfm; do
    count=$(tar -tzf "$ARCHIVE" | awk -F/ -v base="notecraft-$VERSION-linux-$ARCH" -v format="$format" \
        '$1 == base && $2 == "share" && $3 == "notecraft" && $4 == "demo" && $5 == "welcome-to-notecraft" && $6 == format && $7 ~ /^(1[0-9]|2[0-9])-[a-z][a-z]$/ { found[$7] = 1 } END { print length(found) }')
    [ "$count" -eq 18 ] || { echo "$format package contains $count language folders, expected 18" >&2; exit 1; }
done
echo "linux paired-demo packaging smoke test passed: $ARCHIVE"

if command -v nfpm >/dev/null 2>&1 && command -v dpkg-deb >/dev/null 2>&1; then
    PKG_DIST="$(mktemp -d)"
    trap 'rm -rf "$DIST" "$PKG_DIST"' EXIT
    # NOTECRAFT_TEST_ARCH=0 leaves out the Arch package (the release workflow checks it in its own step).
    if [ "${NOTECRAFT_TEST_ARCH:-1}" = 1 ]; then pkg_formats="deb arch"; else pkg_formats="deb"; fi
    DIST="$PKG_DIST" "$ROOT/packaging/linux/package.sh" --skip-build --formats "$pkg_formats"
    DEB="$PKG_DIST/notecraft-$VERSION-linux-$ARCH.deb"
    dpkg-deb -c "$DEB" | grep -F "/usr/share/notecraft/demo/welcome-to-notecraft/html/00-start/welcome/index.html" >/dev/null
    dpkg-deb -c "$DEB" | grep -F "/usr/share/notecraft/demo/welcome-to-notecraft/cmgfm/00-start/welcome/index.md" >/dev/null
    dpkg-deb -c "$DEB" | grep -F "/usr/share/notecraft/voice/ggml-base-q5_1.bin" >/dev/null
    if [ "${NOTECRAFT_TEST_ARCH:-1}" = 1 ]; then
        ARCH_PKG="$PKG_DIST/notecraft-$VERSION-linux-$ARCH.pkg.tar.zst"
        [ -s "$ARCH_PKG" ] || { echo "missing Arch package: $ARCH_PKG" >&2; exit 1; }
        tar --zstd -tf "$ARCH_PKG" > "$PKG_DIST/arch-contents"
        for path in usr/bin/notecraft usr/share/metainfo/com.alientechsoftware.notecraft.metainfo.xml \
            usr/share/notecraft/demo/welcome-to-notecraft/html/00-start/welcome/index.html \
            usr/share/notecraft/demo/welcome-to-notecraft/cmgfm/00-start/welcome/index.md; do
            sed 's|^\./||' "$PKG_DIST/arch-contents" | grep -Fx "$path" >/dev/null
        done
    fi
    echo "paired-demo package checks passed: $pkg_formats"
fi
