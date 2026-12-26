#!/bin/bash
# Verify a stapled distribution image and its adjacent checksum without opening the app.
set -euo pipefail
if [[ $# != 2 || ! $2 =~ ^[A-Z0-9]{10}$ ]]; then
    echo "Usage: bash scripts/verify-release.sh PATH_TO_NOTARIZED_DMG TEAM_ID" >&2
    exit 2
fi
image=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
team=$2
cd "$(dirname "$0")/.."
name=$(cat PRODUCT_NAME)
file=$(basename "$image")
if [[ ! $file =~ ^NotepadRR-([0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?)-([1-9][0-9]*)-(arm64|x86_64)-notarized\.dmg$ ]]; then
    echo "Unexpected release filename $file" >&2
    exit 1
fi
version=${BASH_REMATCH[1]}
build=${BASH_REMATCH[3]}
arch=${BASH_REMATCH[4]}
expected=$(cat "$image.sha256")
actual=$(cd "$(dirname "$image")" && shasum -a 256 "$file")
[[ $actual == "$expected" ]] || { echo "Checksum mismatch for $file" >&2; exit 1; }
codesign --verify --strict "$image"
details=$(codesign -dv --verbose=4 "$image" 2>&1)
grep -qx "TeamIdentifier=$team" <<<"$details"
grep -qx 'Identifier=me\.ymg\.notepadrr\.dmg' <<<"$details"
grep -q '^Authority=Developer ID Application:' <<<"$details"
grep -q '^Timestamp=.' <<<"$details"
xcrun stapler validate "$image"
spctl --assess --type open --context context:primary-signature --verbose=2 "$image"
hdiutil verify "$image"
mountdir=$(mktemp -d "${TMPDIR:-/tmp}/notepadrr-check.XXXXXX")
mounted=0
cleanup() {
    if (( mounted )); then hdiutil detach "$mountdir" || return 1; fi
    rmdir "$mountdir"
}
trap cleanup EXIT
hdiutil attach "$image" -readonly -nobrowse -noautoopen -mountpoint "$mountdir"
mounted=1
[[ "$(readlink "$mountdir/Applications")" == /Applications ]]
python3 scripts/verify-bundle.py "$mountdir/$name.app" "$version" "$build" --team "$team" --arch "$arch"
spctl --assess --type execute --verbose=2 "$mountdir/$name.app"
echo "Verified $file and its contents"
