#!/bin/bash
set -euo pipefail
app=$1
plugin="$app/Contents/PlugIns/NotepadRRPreview.appex"
mkdir -p "$plugin/Contents/MacOS"
xcrun clang -Os -Wall -Wextra -Werror -fobjc-arc -fblocks -fapplication-extension \
    -mmacosx-version-min=14.0 -framework Foundation -framework UniformTypeIdentifiers \
    -framework QuickLookUI -Wl,-e,_NSExtensionMain mac/QuickLook/{PreviewProvider,TextPreview}.m \
    -o "$plugin/Contents/MacOS/NotepadRRPreview"
python3 - "$app/Contents/Info.plist" "$plugin/Contents/Info.plist" <<'PY'
import plistlib, sys
from pathlib import Path
app = plistlib.loads(Path(sys.argv[1]).read_bytes())
types = [uti for entry in app["CFBundleDocumentTypes"] for uti in entry["LSItemContentTypes"]]
types.extend(entry["UTTypeIdentifier"] for entry in app["UTImportedTypeDeclarations"])
types.extend([
    "public.utf16-external-plain-text", "public.c-source", "public.c-header",
    "public.c-plus-plus-source", "public.c-plus-plus-header", "public.objective-c-source",
    "public.swift-source", "public.shell-script", "public.python-script",
    "public.ruby-script", "com.sun.java-source",
])
info = {key: app[key] for key in ("CFBundleVersion", "CFBundleShortVersionString", "LSMinimumSystemVersion")}
info.update({
    "CFBundleName": "NotepadRRPreview",
    "CFBundleDisplayName": app["CFBundleDisplayName"] + " Quick Look",
    "CFBundleExecutable": "NotepadRRPreview",
    "CFBundleIdentifier": app["CFBundleIdentifier"] + ".quicklook",
    "CFBundlePackageType": "XPC!",
    "NSExtension": {
        "NSExtensionPointIdentifier": "com.apple.quicklook.preview",
        "NSExtensionPrincipalClass": "NRRTextPreviewProvider",
        "NSExtensionAttributes": {
            "QLIsDataBasedPreview": True,
            "QLSupportsSearchableItems": False,
            "QLSupportedContentTypes": types,
        },
    },
})
Path(sys.argv[2]).write_bytes(plistlib.dumps(info))
PY
plutil -lint "$plugin/Contents/Info.plist"
codesign --force --sign - --options runtime --entitlements mac/QuickLook/Extension.entitlements "$plugin"
codesign --verify --strict "$plugin"
