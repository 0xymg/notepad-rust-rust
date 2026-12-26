#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Point the tests at a verified copy of the app extracted from the candidate DMG.
app=${NRR_TEST_APP:-"dist/gpui/$(cat PRODUCT_NAME).app"}
info="$app/Contents/PlugIns/NotepadRRPreview.appex/Contents/Info.plist"
[[ -f "$info" ]] || { echo "Run scripts/package-gpui.sh first." >&2; exit 1; }
arch=$(lipo -archs "$app/Contents/MacOS/$(cat PRODUCT_NAME)")
stage=$(mktemp -d "$PWD/target/preview-test-XXXXXX")
trap 'rm -rf "$stage"' EXIT
xcrun clang -arch "$arch" -Os -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework UniformTypeIdentifiers -framework QuickLookUI \
    mac/QuickLook/{PreviewProvider,TextPreview,PreviewTests}.m -o "$stage/PreviewTests"
"$stage/PreviewTests" "$stage" "$info"
