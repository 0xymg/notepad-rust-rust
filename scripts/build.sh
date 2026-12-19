#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --locked --offline --release
name=$(cat PRODUCT_NAME)
[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9.\ _-]*$ ]] || { echo "Invalid PRODUCT_NAME" >&2; exit 1; }
app="dist/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/cache
cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIconFile</key><string>AppIcon.icns</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleIdentifier</key><string>me.ymg.notepadrr.appkit</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>Text</string><key>LSItemContentTypes</key><array><string>public.text</string><string>public.json</string></array>
<key>CFBundleTypeRole</key><string>Editor</string><key>LSHandlerRank</key><string>Alternate</string></dict></array>
</dict></plist>
PLIST
swiftc -target arm64-apple-macosx14.0 -module-cache-path target/cache -O -whole-module-optimization mac/*.swift target/release/librspad.a -o "$app/Contents/MacOS/$name"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
