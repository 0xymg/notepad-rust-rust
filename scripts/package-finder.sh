#!/bin/bash
set -euo pipefail
app=$1
info="$app/Contents/Info.plist"
plugin="$app/Contents/PlugIns/NotepadRR.appex"
id=$(plutil -extract CFBundleIdentifier raw "$info")
name=$(plutil -extract CFBundleDisplayName raw "$info")
build=$(plutil -extract CFBundleVersion raw "$info")
version=$(plutil -extract CFBundleShortVersionString raw "$info")
release=$(plutil -extract NRRReleaseVersion raw "$info")
mkdir -p "$plugin/Contents/MacOS" "$plugin/Contents/Resources"
"$app/Contents/MacOS/$name" --list-file-associations > "$plugin/Contents/Resources/TextExtensions.json"
sips -z 32 32 assets/AppIcon.png --out "$plugin/Contents/Resources/MenuIcon.png" >/dev/null
xcrun clang -arch "$(lipo -archs "$app/Contents/MacOS/$name")" -Os -Wall -Werror -fobjc-arc -fblocks -fapplication-extension \
    -mmacosx-version-min=14.0 -framework AppKit -framework Foundation \
    -framework UniformTypeIdentifiers -framework FinderSync -Wl,-e,_NSExtensionMain \
    mac/Finder/FinderSync.m mac/Finder/Selection.m -o "$plugin/Contents/MacOS/NotepadRR"
cat > "$plugin/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>nrr</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleExecutable</key><string>NotepadRR</string>
<key>CFBundleIdentifier</key><string>$id.finder</string>
<key>CFBundlePackageType</key><string>XPC!</string>
<key>CFBundleVersion</key><string>$build</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>NRRReleaseVersion</key><string>$release</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
<key>LSUIElement</key><true/>
<key>NSExtension</key><dict>
    <key>NSExtensionAttributes</key><dict/>
    <key>NSExtensionPointIdentifier</key><string>com.apple.FinderSync</string>
    <key>NSExtensionPrincipalClass</key><string>NotepadRRFinder</string>
</dict>
</dict></plist>
PLIST
plutil -lint "$plugin/Contents/Info.plist"
codesign --force --sign - --options runtime --entitlements mac/Finder/Extension.entitlements "$plugin"
codesign --verify --strict "$plugin"
