#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Point the tests at a verified copy of the app extracted from the candidate DMG.
app=${NRR_TEST_APP:-"dist/gpui/$(cat PRODUCT_NAME).app"}
icon="$app/Contents/PlugIns/NotepadRR.appex/Contents/Resources/MenuIcon.png"
[[ -f "$icon" ]] || { echo "Run scripts/package-gpui.sh first." >&2; exit 1; }
arch=$(lipo -archs "$app/Contents/MacOS/$(cat PRODUCT_NAME)")
stage=$(mktemp -d "$PWD/target/menu-test-XXXXXX")
trap 'rm -rf "$stage"' EXIT
contents="$stage/MenuTest.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$icon" "$contents/Resources/"
cp "$(dirname "$icon")/TextExtensions.json" "$contents/Resources/"
xcrun clang -arch "$arch" -Wall -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework AppKit -framework UniformTypeIdentifiers \
    -framework FinderSync mac/Finder/MenuIconTests.m mac/Finder/Selection.m -o "$contents/MacOS/MenuTest"
"$app/Contents/MacOS/$(cat PRODUCT_NAME)" --list-file-associations > "$stage/extensions.json"
"$contents/MacOS/MenuTest" "$stage/extensions.json"
xcrun clang -arch "$arch" -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework AppKit -framework UniformTypeIdentifiers \
    -framework FinderSync mac/Finder/SetupTests.m mac/Finder/WelcomePanel.m mac/Finder/Preferences.m -o "$stage/SetupTests"
"$stage/SetupTests"
xcrun clang -arch "$arch" -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework AppKit mac/Finder/SelectionTests.m -o "$stage/SelectionTests"
"$stage/SelectionTests"
xcrun clang -arch "$arch" -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework AppKit -framework UniformTypeIdentifiers \
    mac/Finder/AssociationTests.m -o "$stage/AssociationTests"
"$stage/AssociationTests" "$stage/extensions.json"
