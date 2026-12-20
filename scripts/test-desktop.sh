#!/bin/bash
# Needs an interactive macOS login. Uses disposable homes and private pasteboards.
set -euo pipefail
ulimit -c 0
cd "$(dirname "$0")/.."
app=${1:-}
name="$(cat PRODUCT_NAME)Check"
if [[ $# != 1 || ${app##*/} != "$name.app" || ! -d "$app" ]]; then
    echo "Usage: bash scripts/test-desktop.sh PATH_TO_DIAGNOSTIC_APP" >&2
    exit 2
fi
id=$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")
[[ "$id" == me.ymg.notepadrr.check.* ]] || { echo "Expected the diagnostics build" >&2; exit 2; }
codesign --verify --deep --strict "$app"
version=$(plutil -extract NRRReleaseVersion raw "$app/Contents/Info.plist")
[[ "$version" == "$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)" ]] || exit 2
stage=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
trap 'rm -rf "$stage"' EXIT
report=$(mktemp -d "$PWD/target/desktop-results-XXXXXX")
echo "NotepadRR $version desktop checks in $report"
xcrun clang -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework Foundation -framework AppKit mac/Finder/SelectionTests.m -o "$stage/SelectionTests"
status=0
if ! "$stage/SelectionTests" --require-board > "$report/selection.log" 2>&1; then status=1; fi
tail -3 "$report/selection.log"
for width in 1000 440; do
    echo "Checking focus and first frame at $width points"
    ditto "$app" "$stage/$name.app"
    if [[ $width == 440 ]]; then touch "$stage/narrow-window"; fi
    if HOME="$stage" python3 scripts/gpui-probe.py "$stage/$name.app" 3 > "$report/$width.log" 2>&1; then
        mv "$stage/launch.json" "$report/$width.json"
        tail -6 "$report/$width.log"
    else
        head -3 "$report/$width.log" >&2
        status=1
    fi
    rm -rf "$stage"
    stage=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
done
if (( status )); then echo "Desktop checks incomplete" >&2; exit 1; fi
echo "PASS desktop launch, focus and Finder selection transfer"
