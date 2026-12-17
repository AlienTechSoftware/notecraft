#!/usr/bin/env bash
# Copies the licence texts every package must carry into one folder (issue #851):
# everything in licenses/ (the PDF rendering notices), and the bundled fonts' own licences
# under licenses/fonts. The SIL Open Font License asks for its text to travel with each copy
# of the fonts, and NOTICE only names it. packaging/windows/package.ps1 does the same for
# Windows; keep the two lists alike.
#
# usage: packaging/stage-licences.sh <repository root> <destination folder>
set -euo pipefail

ROOT="${1:?usage: stage-licences.sh <root> <destination>}"
DEST="${2:?usage: stage-licences.sh <root> <destination>}"

mkdir -p "$DEST/fonts"
cp -R "$ROOT/licenses/." "$DEST/"
shopt -s nullglob
font_licences=("$ROOT"/.notecraft-assets/shared/fonts/OFL-*.txt "$ROOT"/.notecraft-assets/shared/fonts/UFL-*.txt "$ROOT"/.notecraft-assets/shared/fonts/LICENSE-*.md "$ROOT"/.notecraft-assets/shared/fonts/katex/OFL-*.txt)
shopt -u nullglob
for file in "${font_licences[@]}"; do
    cp "$file" "$DEST/fonts/"
done
cp "$ROOT/.notecraft-assets/shared/dictionaries/pt_BR.LICENSE.txt" "$DEST/pt_BR.LICENSE.txt"

for required in PDF-RENDERING-NOTICES.txt pt_BR.LICENSE.txt fonts/OFL-NotoSans.txt fonts/OFL-KaTeX.txt fonts/UFL-Ubuntu.txt; do
    [ -s "$DEST/$required" ] || { echo "licence text missing from the package: $required" >&2; exit 1; }
done
