#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/package-gpui.sh
name=$(cat PRODUCT_NAME)
app="dist/gpui/$name.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
build=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
arch=$(lipo -archs "$app/Contents/MacOS/$name")
[[ "$arch" == arm64 ]] || { echo "Expected an Apple Silicon build." >&2; exit 1; }
image="dist/$name-$version-$build-$arch.dmg"
stage=$(mktemp -d "$PWD/target/image-XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/volume"
ditto --noextattr --noqtn "$app" "$stage/volume/$name.app"
ln -s /Applications "$stage/volume/Applications"
codesign --verify --deep --strict "$stage/volume/$name.app"
# Build a read-only HFS+ volume without mounting a writable disk image.
hdiutil makehybrid -hfs -hfs-volume-name "NotepadRR $version" \
    -hfs-openfolder "$stage/volume" -o "$stage/volume.dmg" "$stage/volume"
hdiutil convert "$stage/volume.dmg" -format UDZO -imagekey zlib-level=9 -o "$stage/package.dmg"
hdiutil verify "$stage/package.dmg"
mv "$stage/package.dmg" "$image"
(cd dist && shasum -a 256 "$(basename "$image")" > "$(basename "$image").sha256")
echo "$image"
