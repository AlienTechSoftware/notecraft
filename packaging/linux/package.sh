#!/usr/bin/env bash
# Build NoteCraft Linux release packages from one staged FHS tree.
#
# Usage:
#   packaging/linux/package.sh [--skip-build] [--no-voice] [--formats "tar appimage deb rpm arch flatpak"]
#
# The default format is tar. All formats need CMake 3.20+, a C/C++ toolchain and the ALSA
# development headers (libasound2-dev on Debian and Ubuntu); see .github/scripts/linux-deps.sh.
# AppImage needs appimagetool. Deb, rpm, and arch need nfpm.
# Flatpak needs flatpak (and optionally flatpak-builder). Missing optional tools are reported
# as errors only when their format is requested.
#
# The app is built with the voice feature, so Insert > Record Audio and Dictate can open the
# microphone. --no-voice builds without it, as a plain `cargo build` does.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# The shared assets checkout (cargo xtask assets-fetch); NOTECRAFT_ASSETS points at another one.
ASSETS="${NOTECRAFT_ASSETS:-$ROOT/.notecraft-assets}"
VERSION="$(tr -d '\r' < "$ROOT/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\([^"]*\)"$/\1/p' | head -n 1)"
[[ -n "$VERSION" ]] || { echo "could not read workspace package version from Cargo.toml" >&2; exit 1; }
ARCH="$(uname -m)"
case "$ARCH" in
    x86_64) NFPM_ARCH=amd64 ;;
    aarch64|arm64) ARCH=aarch64; NFPM_ARCH=arm64 ;;
    *) echo "unsupported Linux architecture: $ARCH" >&2; exit 2 ;;
esac

SKIP_BUILD=0
VOICE=1
FORMATS="tar"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-build) SKIP_BUILD=1; shift ;;
        --no-voice) VOICE=0; shift ;;
        --formats) FORMATS="${2:?--formats needs a value}"; shift 2 ;;
        -h|--help) sed -n '2,14p' "$0"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
FORMATS="$(printf '%s' "$FORMATS" | tr ',' ' ')"
for format in $FORMATS; do
    case "$format" in tar|appimage|deb|rpm|arch|flatpak) ;; *) echo "unknown format: $format" >&2; exit 2 ;; esac
done

DIST="${DIST:-$ROOT/dist/linux}"
WORK="${CARGO_TARGET_DIR:-$ROOT/target}/linux-package"
STAGE="$WORK/root"
BASENAME="notecraft-$VERSION-linux-$ARCH"

has_format() { case " $FORMATS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }
need_command() { command -v "$1" >/dev/null 2>&1 || { echo "required tool not found: $1" >&2; exit 1; }; }

echo "==> NoteCraft $VERSION for Linux $ARCH ($FORMATS)"
mkdir -p "$DIST"
rm -rf "$WORK"

if [ "$SKIP_BUILD" = 0 ]; then
    FEATURES=()
    if [ "$VOICE" = 1 ]; then FEATURES=(--features notecraft/voice); fi
    (cd "$ROOT" && cargo build --release --locked -p notecraft -p notecraft-cli ${FEATURES[@]+"${FEATURES[@]}"})
fi

BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/notecraft"
[ -x "$BIN" ] || { echo "release binary not found: $BIN" >&2; exit 1; }
install -Dm755 "$BIN" "$STAGE/usr/bin/notecraft"
CLI_BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/notecraft-cli"
[ -x "$CLI_BIN" ] || { echo "CLI binary not found: $CLI_BIN" >&2; exit 1; }
install -Dm755 "$CLI_BIN" "$STAGE/usr/bin/notecraft-cli"
VOICE_STAGE="$STAGE/usr/share/notecraft/voice"
cmake "-DBIN_DIR=$VOICE_STAGE" "-DMODEL_DIR=$VOICE_STAGE" \
    "-DWORK_DIR=${CARGO_TARGET_DIR:-$ROOT/target}/transcription-package" -P "$ROOT/packaging/stage-transcription.cmake"
install -Dm644 "$ROOT/packaging/linux/com.alientechsoftware.notecraft.desktop" \
    "$STAGE/usr/share/applications/com.alientechsoftware.notecraft.desktop"
install -Dm644 "$ROOT/packaging/linux/com.alientechsoftware.notecraft.metainfo.xml" \
    "$STAGE/usr/share/metainfo/com.alientechsoftware.notecraft.metainfo.xml"

for size in 32 64 128 256 512; do
    install -Dm644 "$ASSETS/shared/brand/notecraft-$size.png" \
        "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/com.alientechsoftware.notecraft.png"
done
# Send to NoteCraft (issue #818): the CUPS backend, the script that hands a print to the person
# who printed it, the printer's PPD, and the units that start NoteCraft when a print arrives.
install -Dm700 "$ROOT/packaging/linux/cups/notecraft" "$STAGE/usr/lib/cups/backend/notecraft"
install -Dm755 "$ROOT/packaging/linux/cups/notecraft-print-deliver" "$STAGE/usr/lib/notecraft/notecraft-print-deliver"
install -Dm644 "$ROOT/packaging/linux/cups/send-to-notecraft.ppd" "$STAGE/usr/share/notecraft/cups/send-to-notecraft.ppd"
install -Dm644 "$ROOT/packaging/linux/cups/notecraft-print.path" "$STAGE/usr/lib/systemd/user/notecraft-print.path"
install -Dm644 "$ROOT/packaging/linux/cups/notecraft-print.service" "$STAGE/usr/lib/systemd/user/notecraft-print.service"
# Optional package hooks differ from the strict scripts embedded by File > Options.
mkdir -p "$WORK/scripts"
for hook in add-printer remove-printer; do
    sed '2iNOTECRAFT_PACKAGE_HOOK=1' "$ROOT/packaging/linux/cups/$hook.sh" > "$WORK/scripts/$hook.sh"
    chmod 0755 "$WORK/scripts/$hook.sh"
done
mkdir -p "$STAGE/usr/share/doc/notecraft"
install -Dm644 "$ROOT/LICENSE-MIT" "$STAGE/usr/share/doc/notecraft/LICENSE-MIT"
install -Dm644 "$ROOT/LICENSE-APACHE" "$STAGE/usr/share/doc/notecraft/LICENSE-APACHE"
install -Dm644 "$ROOT/NOTICE" "$STAGE/usr/share/doc/notecraft/NOTICE"
bash "$ROOT/packaging/stage-licences.sh" "$ROOT" "$STAGE/usr/share/doc/notecraft/licenses"

# The app offers both generated formats on first launch of each app version.
DEMO_SOURCE="$ROOT/docs/demo/DemoNotebook"
for format in html cmgfm; do
    [ -d "$DEMO_SOURCE/$format" ] || { echo "required $format demo format is missing" >&2; exit 1; }
    [ -f "$DEMO_SOURCE/$format/_node.toml" ] || { echo "required $format demo notebook is missing" >&2; exit 1; }
    count=$(find "$DEMO_SOURCE/$format" -mindepth 1 -maxdepth 1 -type d -regex '.*/\(1[0-9]\|2[0-9]\)-.*' | wc -l)
    [ "$count" -eq 17 ] || { echo "$format demo has $count language folders, expected 17" >&2; exit 1; }
done
DEMO_DEST="$STAGE/usr/share/notecraft/demo/welcome-to-notecraft"
mkdir -p "$DEMO_DEST"
cp -R "$DEMO_SOURCE/." "$DEMO_DEST/"
[ -f "$DEMO_DEST/html/_node.toml" ] && [ -f "$DEMO_DEST/html/00-start/welcome/index.html" ] && \
    [ -f "$DEMO_DEST/cmgfm/_node.toml" ] && [ -f "$DEMO_DEST/cmgfm/00-start/welcome/index.md" ] || {
    echo "paired demo payload was not staged" >&2; exit 1;
}

# The Flatpak bundle repackages the tarball. A run that asks for flatpak without tar reuses a tarball an earlier run
# wrote (and leaves it), or writes one only for the bundle and removes it afterwards.
TAR_FOR_FLATPAK=0
if has_format flatpak && ! has_format tar && [ ! -f "$DIST/$BASENAME.tar.gz" ]; then
    TAR_FOR_FLATPAK=1
fi

if has_format tar || [ "$TAR_FOR_FLATPAK" = 1 ]; then
    mkdir -p "$DIST/tar"
    rm -rf "$DIST/tar/$BASENAME"
    cp -R "$STAGE/usr" "$DIST/tar/$BASENAME"
    tar -C "$DIST/tar" -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
    echo "wrote $DIST/$BASENAME.tar.gz"
fi

if has_format deb || has_format rpm || has_format arch; then
    need_command nfpm
    NFPM_SED_ARGS=(
        -e "s|\${STAGE}|$STAGE|g"
        -e "s|\${WORK}|$WORK|g"
        -e "s|\${VERSION}|$VERSION|g"
        -e "s|\${NFPM_ARCH}|$NFPM_ARCH|g"
    )
    NFPM_ARCH="$NFPM_ARCH" VERSION="$VERSION" STAGE="$STAGE" \
        sed "${NFPM_SED_ARGS[@]}" "$ROOT/packaging/linux/nfpm.yaml" > "$WORK/nfpm.yaml"
    for format in deb rpm; do
        if has_format "$format"; then
            nfpm package -f "$WORK/nfpm.yaml" -p "$format" -t "$DIST/$BASENAME.$format"
            echo "wrote $DIST/$BASENAME.$format"
        fi
    done
    if has_format arch; then
        nfpm package -f "$WORK/nfpm.yaml" -p archlinux -t "$DIST/$BASENAME.pkg.tar.zst"
        echo "wrote $DIST/$BASENAME.pkg.tar.zst"
    fi
fi

if has_format flatpak; then
    TARBALL="$DIST/$BASENAME.tar.gz"
    DIST="$DIST" "$ROOT/packaging/linux/flatpak-bundle.sh" --no-test "$TARBALL"
    if [ "$TAR_FOR_FLATPAK" = 1 ]; then
        rm -f "$TARBALL"
    fi
fi

if has_format appimage; then
    need_command appimagetool
    APPDIR="$WORK/NoteCraft.AppDir"
    cp -R "$STAGE" "$APPDIR"
    install -Dm755 "$ROOT/packaging/linux/AppRun" "$APPDIR/AppRun"
    # AppImage managers (AppImageUpdate, AppManager) find newer releases from the update information
    # embedded in the image and the .zsync file published beside it (issue #743). The release
    # assets are named notecraft-<version>-linux-<arch>.AppImage, so the pattern matches any version.
    # Set APPIMAGE_UPDATE_REPO to "" to build an image without update information.
    UPDATE_REPO="${APPIMAGE_UPDATE_REPO-${GITHUB_REPOSITORY:-AlienTechSoftware/notecraft}}"
    HOMEPAGE="https://github.com/${UPDATE_REPO:-AlienTechSoftware/notecraft}"
    {
        sed 's/^Exec=.*/Exec=AppRun %U/; s/^TryExec=.*/TryExec=AppRun/' \
            "$ROOT/packaging/linux/com.alientechsoftware.notecraft.desktop"
        echo "X-AppImage-Name=NoteCraft"
        echo "X-AppImage-Version=$VERSION"
        echo "X-AppImage-Arch=$ARCH"
        echo "X-AppImage-Homepage=$HOMEPAGE"
        if [ -n "$UPDATE_REPO" ]; then
            echo "X-AppImage-UpdateURL=$HOMEPAGE"
        fi
    } > "$APPDIR/com.alientechsoftware.notecraft.desktop"
    install -Dm644 "$ASSETS/shared/brand/notecraft-256.png" "$APPDIR/com.alientechsoftware.notecraft.png"
    UPDATE_ARGS=()
    if [ -n "$UPDATE_REPO" ]; then
        UPDATE_ARGS=(--updateinformation "gh-releases-zsync|${UPDATE_REPO%%/*}|${UPDATE_REPO#*/}|latest|notecraft-*-linux-$ARCH.AppImage.zsync")
    fi
    rm -f "$DIST/$BASENAME.AppImage" "$DIST/$BASENAME.AppImage.zsync"
    APPDIR="$(cd "$APPDIR" && pwd)"
    (cd "$DIST" && appimagetool "${UPDATE_ARGS[@]}" "$APPDIR" "$BASENAME.AppImage")
    echo "wrote $DIST/$BASENAME.AppImage"
    if [ -n "$UPDATE_REPO" ]; then
        # appimagetool writes the .zsync itself when it can; otherwise zsyncmake does.
        if [ ! -f "$DIST/$BASENAME.AppImage.zsync" ]; then
            need_command zsyncmake
            (cd "$DIST" && zsyncmake -u "$BASENAME.AppImage" -o "$BASENAME.AppImage.zsync" "$BASENAME.AppImage")
        fi
        echo "wrote $DIST/$BASENAME.AppImage.zsync"
    fi
fi

"$STAGE/usr/bin/notecraft" --version
"$STAGE/usr/bin/notecraft-cli" --version
echo "==> done: $DIST"
