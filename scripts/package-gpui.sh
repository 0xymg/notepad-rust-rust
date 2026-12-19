#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=$(cat PRODUCT_NAME)
[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9.\ _-]*$ ]] || exit 1
id="sh.312.rspad.gpui"
if [[ "${1:-}" == "--diagnostics" ]]; then
    directory=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
    id="$id.check.$(basename "$directory")"
    name="${name}Check"
    app="$directory/$name.app"
    scripts/gpui.sh build --locked --features diagnostics
else
    app="dist/gpui/$name.app"
    scripts/gpui.sh build --locked
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp gpui/target/release/rspad-gpui "$app/Contents/MacOS/.$name.new"
mv -f "$app/Contents/MacOS/.$name.new" "$app/Contents/MacOS/$name"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIconFile</key><string>AppIcon.icns</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleIdentifier</key><string>$id</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>18</string>
<key>CFBundleShortVersionString</key><string>0.9.9</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>14.0</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
