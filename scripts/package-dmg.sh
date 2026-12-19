#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
identity=
suffix=
if (( $# )); then
    if [[ $# != 3 || $1 != --developer-id || ! $2 =~ ^[A-Fa-f0-9]{40}$ || ! $3 =~ ^[A-Z0-9]{10}$ ]]; then
        echo "Usage: scripts/package-dmg.sh [--developer-id IDENTITY_SHA1 TEAM_ID]" >&2
        exit 2
    fi
    identity=$2
    team=$3
    suffix=-signed
fi
scripts/package-gpui.sh
name=$(cat PRODUCT_NAME)
app="dist/gpui/$name.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
build=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
arch=$(lipo -archs "$app/Contents/MacOS/$name")
[[ "$arch" == arm64 ]] || { echo "Expected an Apple Silicon build." >&2; exit 1; }
image="dist/$name-$version-$build-$arch$suffix.dmg"
stage=$(mktemp -d "$PWD/target/image-XXXXXX")
mounted=0
cleanup() {
    if (( mounted )); then
        hdiutil detach "$stage/check" || return 1
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
mkdir "$stage/volume" "$stage/check"
copy="$stage/volume/$name.app"
plugin="$copy/Contents/PlugIns/NotepadRR.appex"
preview="$copy/Contents/PlugIns/NotepadRRPreview.appex"
ditto --noextattr --noqtn "$app" "$copy"
ln -s /Applications "$stage/volume/Applications"
if [[ -n "$identity" ]]; then
    codesign --force --timestamp --options runtime --sign "$identity" \
        --entitlements mac/Finder/Extension.entitlements "$plugin"
    codesign --force --timestamp --options runtime --sign "$identity" \
        --entitlements mac/QuickLook/Extension.entitlements "$preview"
    codesign --force --timestamp --options runtime --sign "$identity" "$copy"
    for component in "$plugin" "$preview" "$copy"; do
        details=$(codesign -dv --verbose=4 "$component" 2>&1)
        grep -q '^Authority=Developer ID Application:' <<<"$details"
        grep -qx "TeamIdentifier=$team" <<<"$details"
        grep -q '^Timestamp=' <<<"$details"
        grep -q 'flags=.*runtime' <<<"$details"
    done
fi
codesign --verify --deep --strict "$copy"
dmg="$stage/package.dmg"
# DiscRecording's makehybrid adds FinderInfo to every bundle entry, which
# breaks strict signature validation when the image is copied to Applications.
hdiutil create -fs HFS+ -volname "$name $version ($build)" -format UDZO \
    -imagekey zlib-level=9 -srcfolder "$stage/volume" "$dmg"
if [[ -n "$identity" ]]; then
    codesign --force --timestamp --sign "$identity" --identifier me.ymg.notepadrr.dmg "$dmg"
    codesign --verify --strict "$dmg"
fi
hdiutil verify "$dmg"
hdiutil attach "$dmg" -readonly -nobrowse -noautoopen -mountpoint "$stage/check"
mounted=1
[[ "$(readlink "$stage/check/Applications")" == /Applications ]]
codesign --verify --deep --strict "$stage/check/$name.app"
hdiutil detach "$stage/check"
mounted=0
mv "$dmg" "$image"
(cd dist && shasum -a 256 "$(basename "$image")" > "$(basename "$image").sha256")
echo "$image"
