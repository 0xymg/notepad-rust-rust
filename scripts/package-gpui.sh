#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=$(cat PRODUCT_NAME)
[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9.\ _-]*$ ]] || exit 1
id="me.ymg.notepadrr"
short_name=nrr
version=$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
if [[ "${1:-}" == "--diagnostics" ]]; then
    directory=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
    id="$id.check.$(basename "$directory")"
    name="${name}Check"
    short_name="$name"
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
<key>CFBundleName</key><string>$short_name</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleIdentifier</key><string>$id</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>32</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>14.0</string>
</dict></plist>
PLIST
if [[ "${1:-}" != "--diagnostics" ]]; then
    # Keep test apps out of Finder's list of document and URL handlers.
    python3 - "$app/Contents/Info.plist" <<'PYPLIST'
import plistlib, sys
from pathlib import Path
path = Path(sys.argv[1])
info = plistlib.loads(path.read_bytes())
info["CFBundleDocumentTypes"] = [{
    "CFBundleTypeName": "Plain text",
    "CFBundleTypeRole": "Editor",
    "LSHandlerRank": "Default",
    "LSItemContentTypes": ["public.plain-text"],
}, {
    "CFBundleTypeName": "Text and source code",
    "CFBundleTypeRole": "Editor",
    "LSHandlerRank": "Alternate",
    "LSItemContentTypes": [
        "public.source-code", "public.script",
        "public.utf8-plain-text", "public.utf16-plain-text",
        "public.json", "public.xml", "public.html", "public.yaml",
        "public.delimited-values-text", "public.comma-separated-values-text",
        "public.tab-separated-values-text", "net.daringfireball.markdown",
        "com.apple.log", "public.css", "public.javascript",
    ],
}]
# Fallback types for text formats that can otherwise have a dynamic UTI.
# Imported declarations defer to the type owner when one is installed.
info["UTImportedTypeDeclarations"] = [{
    "UTTypeIdentifier": identifier,
    "UTTypeDescription": description,
    "UTTypeConformsTo": [parent],
    "UTTypeTagSpecification": {"public.filename-extension": extensions},
} for identifier, description, parent, extensions in [
    ("org.rust-lang.rust-source", "Rust source", "public.source-code", ["rs"]),
    ("org.golang.go-source", "Go source", "public.source-code", ["go"]),
    ("org.toml-lang.toml", "TOML", "public.plain-text", ["toml"]),
    ("public.sql", "SQL", "public.source-code", ["sql"]),
    ("org.jsonlines.jsonl", "JSON Lines", "public.plain-text", ["jsonl", "ndjson"]),
    (info["CFBundleIdentifier"] + ".config", "Configuration", "public.plain-text", ["ini", "cfg", "conf"]),
]]
info["CFBundleURLTypes"] = [{
    "CFBundleURLName": info["CFBundleIdentifier"] + ".new",
    "CFBundleURLSchemes": ["nrr-new", "nrr-open"],
    "CFBundleTypeRole": "Editor",
}]
path.write_bytes(plistlib.dumps(info))
PYPLIST
    scripts/package-finder.sh "$app"
    scripts/package-quicklook.sh "$app"
fi
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --options runtime "$app"
codesign --verify --deep --strict "$app"
echo "$app"
