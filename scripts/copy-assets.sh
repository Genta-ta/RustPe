#!/usr/bin/env bash
# Salin aset yang dipakai ulang dari hasil dekompilasi AndroidPE.
# Pemakaian: ANDROIDPE_ROOT=/path/to/AndroidPE_v2.0-14_jadx ./scripts/copy-assets.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="${ANDROIDPE_ROOT:?set ANDROIDPE_ROOT ke direktori AndroidPE_v2.0-14_jadx}"
DST="$ROOT/app/src/main/assets"

mkdir -p "$DST"

for rel in \
    "resources/assets/tree-sitter-queries" \
    "resources/assets/textmate" \
    "resources/assets/fonts" \
    "resources/assets/icons" \
    "resources/assets/terminal/root/proot" \
    "resources/assets/terminal/root/libtalloc.so.2" \
    "resources/assets/lsp" \
    "resources/assets/tools/aapt2" \
    "resources/assets/tooling"; do
    from="$SRC/$rel"
    to="$DST/${rel#resources/assets/}"
    if [[ -e "$from" ]]; then
        mkdir -p "$(dirname "$to")"
        cp -r "$from" "$to"
        echo "copied: ${rel#resources/assets/}"
    else
        echo "skip (tidak ada): $rel"
    fi
done
