#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
info="dist/gpui/$(cat PRODUCT_NAME).app/Contents/PlugIns/NotepadRRPreview.appex/Contents/Info.plist"
[[ -f "$info" ]] || { echo "Run scripts/package-gpui.sh first." >&2; exit 1; }
stage=$(mktemp -d "$PWD/target/preview-test-XXXXXX")
trap 'rm -rf "$stage"' EXIT
xcrun clang -Os -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework UniformTypeIdentifiers -framework QuickLookUI \
    mac/QuickLook/{PreviewProvider,TextPreview,PreviewTests}.m -o "$stage/PreviewTests"
"$stage/PreviewTests" "$stage" "$info"
