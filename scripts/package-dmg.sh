#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
identity=
suffix=
usage() {
    echo "Usage: scripts/package-dmg.sh [--developer-id IDENTITY_SHA1 TEAM_ID] [--prepared-app APP]" >&2
    exit 2
}
if [[ ${1:-} == --developer-id ]]; then
    [[ $# -ge 3 && $2 =~ ^[A-Fa-f0-9]{40}$ && $3 =~ ^[A-Z0-9]{10}$ ]] || usage
    identity=$2
    team=$3
    suffix=-signed
    shift 3
fi
name=$(cat PRODUCT_NAME)
app="dist/gpui/$name.app"
if (( $# )); then
    [[ $# == 2 && $1 == --prepared-app && -d $2 && ! -L $2 ]] || usage
    app=$2
else
    scripts/package-gpui.sh
fi
version=$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)
build=$(sed -n 's|^<key>CFBundleVersion</key><string>\([0-9]*\)</string>$|\1|p' scripts/package-gpui.sh)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ && $build =~ ^[1-9][0-9]*$ ]] || exit 1
python3 scripts/verify-bundle.py "$app" "$version" "$build"
mkdir -p target dist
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
fi
verify_bundle() {
    if [[ -n "$identity" ]]; then
        python3 scripts/verify-bundle.py "$1" "$version" "$build" --team "$team"
    else
        python3 scripts/verify-bundle.py "$1" "$version" "$build"
    fi
}
verify_bundle "$copy"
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
verify_bundle "$stage/check/$name.app"
hdiutil detach "$stage/check"
mounted=0
mv "$dmg" "$image"
(cd dist && shasum -a 256 "$(basename "$image")" > "$(basename "$image").sha256")
echo "$image"
