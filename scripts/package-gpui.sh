#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=$(cat PRODUCT_NAME)
[[ "$name" =~ ^[A-Za-z0-9][A-Za-z0-9.\ _-]*$ ]] || exit 1
id="me.ymg.notepadrr"
short_name=nrr
version=$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)
# Keep the release tag separate from Apple's numeric marketing version.
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ ]]; then
    echo "Expected X.Y.Z or X.Y.Z-rc.N in gpui/Cargo.toml, got $version" >&2
    exit 1
fi
marketing_version=${version%%-*}
# Build for this Mac unless NRR_ARCH names a processor.
case "${NRR_ARCH:-}" in
    "") triple= ;;
    arm64) triple=aarch64-apple-darwin ;;
    x86_64) triple=x86_64-apple-darwin ;;
    *) echo "NRR_ARCH must be arm64 or x86_64, got $NRR_ARCH" >&2; exit 1 ;;
esac
if [[ "${1:-}" == "--diagnostics" ]]; then
    directory=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
    id="$id.check.$(basename "$directory")"
    name="${name}Check"
    short_name="$name"
    app="$directory/$name.app"
    features="--features diagnostics"
    # The feature gives the functions of the application other names than in the release.
    # Where one list has to order both, the build script turns the code on instead.
    if [[ -n "${NRR_ORDER:-}" || "${NRR_DIAGNOSTICS:-}" == 1 ]]; then
        export NRR_DIAGNOSTICS=1
        features=
    fi
else
    app="dist/gpui${NRR_ARCH:+-$NRR_ARCH}/$name.app"
    features=
    # Left over in a shell, it would put the diagnostics code into a release.
    unset NRR_DIAGNOSTICS
fi
executable="${CARGO_TARGET_DIR:-gpui/target}/${triple:+$triple/}release/rspad-gpui"
if [[ -n "${NRR_ORDER:-}" ]]; then
    python3 scripts/order-file.py tools
    mkdir -p target
    export NRR_ORDER_FILE="$PWD/target/order-${NRR_ARCH:-native}.txt"
    # An old list does no harm, and leaving it alone saves a build when nothing changed.
    [[ -e "$NRR_ORDER_FILE" ]] || : > "$NRR_ORDER_FILE"
else
    unset NRR_ORDER_FILE
fi
scripts/gpui.sh build --locked ${triple:+--target "$triple"} $features
if [[ -n "${NRR_ORDER:-}" ]]; then
    # A copy that counts the calls of its functions shows which ones a launch needs. In
    # that order they share pages, and about 8 MiB less of the code stays in memory.
    # This opens windows, so it needs a desktop session. Cargo splits RUSTFLAGS at spaces,
    # which a path may contain, so the flags go the other way.
    counting=$(env -u NRR_ORDER -u NRR_ORDER_FILE -u RUSTFLAGS NRR_DIAGNOSTICS=1 \
        CARGO_TARGET_DIR="$PWD/target/order-build" \
        CARGO_ENCODED_RUSTFLAGS="-Cprofile-generate=$PWD/target/order-build/counts"$'\x1f'"-Cllvm-args=-disable-vp=true" \
        scripts/package-gpui.sh --diagnostics | tail -n 1)
    [[ "$counting" == "$PWD"/target/test-gpui-*/*.app ]]
    trap 'rm -rf "$(dirname "$counting")"' EXIT
    python3 scripts/order-file.py record "$counting" "$executable" "$NRR_ORDER_FILE"
    rm -rf "$(dirname "$counting")"
    trap - EXIT
    scripts/gpui.sh build --locked ${triple:+--target "$triple"} $features
    python3 scripts/order-file.py check "$executable" "$NRR_ORDER_FILE"
fi
if [[ "${1:-}" != "--diagnostics" ]] && nm -j -U "$executable" | grep -q NRRUpdateFixture; then
    echo "The release contains diagnostics code" >&2
    exit 1
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp assets/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp assets/svg/NotepadRR-crab.svg "$app/Contents/Resources/"
cp "$executable" "$app/Contents/MacOS/.$name.new"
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
<key>CFBundleVersion</key><string>84</string>
<key>CFBundleShortVersionString</key><string>$marketing_version</string>
<key>NRRReleaseVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>14.0</string>
</dict></plist>
PLIST
if [[ "${1:-}" != "--diagnostics" ]]; then
    # Keep test apps out of Finder's list of document and URL handlers.
    python3 - "$app/Contents/Info.plist" "$app/Contents/MacOS/$name" <<'PYPLIST'
import json, plistlib, subprocess, sys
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
# Use the platform's document identifiers when available. Do not bind
# ambiguous source suffixes such as .ts to non-text formats like MPEG.
registry = json.loads(subprocess.check_output([sys.argv[2], "--list-file-associations"]))
system_types = {
    "com.apple.applescript.text": "applescript",
    "com.apple.log": "log",
    "com.apple.property-list": "plist",
    "com.apple.rez-source": "r",
    "com.netscape.javascript-source": "js mjs",
    "com.sun.java-source": "java",
    "net.daringfireball.markdown": "markdown md",
    "public.ada-source": "adb ads",
    "public.bash-script": "bash",
    "public.c-header": "h",
    "public.c-plus-plus-header": "h++ hh hpp hxx ipp",
    "public.c-plus-plus-inline-header": "inl",
    "public.c-plus-plus-source": "c++ cc cpp cxx",
    "public.c-source": "c",
    "public.comma-separated-values-text": "csv",
    "public.css": "css",
    "public.fortran-77-source": "f77",
    "public.fortran-90-source": "f90",
    "public.fortran-95-source": "f95",
    "public.fortran-source": "f for",
    "public.geojson": "geojson",
    "public.html": "htm html",
    "public.json": "json",
    "public.lex-source": "ll",
    "public.make-source": "mak mk",
    "public.ndjson": "ndjson",
    "public.objective-c-plus-plus-source": "mm",
    "public.objective-c-source": "m",
    "public.pascal-source": "pas",
    "public.patch-file": "diff patch",
    "public.perl-script": "pl pm",
    "public.php-script": "php php3 php4 phtml",
    "public.plain-text": "text txt",
    "public.python-script": "py",
    "public.rss": "rss",
    "public.ruby-script": "rb",
    "public.shell-script": "sh",
    "public.svg-image": "svg",
    "public.swift-source": "swift",
    "public.tab-separated-values-text": "tsv",
    "public.xhtml": "xhtml",
    "public.xml": "xml",
    "public.yaml": "yaml yml",
    "public.zsh-script": "zsh",
}
known = {ext: uti for uti, extensions in system_types.items() for ext in extensions.split()}
imported = {
    "rs": "org.rust-lang.rust-source", "go": "org.golang.go-source",
    "toml": "org.toml-lang.toml", "sql": "public.sql", "jsonl": "org.jsonlines.jsonl",
}
# Use separate fallback types for unregistered extensions. Registering them
# as a single type would also link their defaults in Launch Services.
info["UTImportedTypeDeclarations"] = []
alternate = info["CFBundleDocumentTypes"][1]["LSItemContentTypes"]
for ext, language in registry.items():
    uti = known.get(ext)
    if not uti:
        uti = imported.get(ext, info["CFBundleIdentifier"] + ".text." + ext.encode().hex())
        info["UTImportedTypeDeclarations"].append({
            "UTTypeIdentifier": uti,
            "UTTypeDescription": f"{language} (.{ext})",
            "UTTypeConformsTo": ["public.plain-text"],
            "UTTypeTagSpecification": {"public.filename-extension": [ext]},
        })
    if uti != "public.plain-text" and uti not in alternate:
        alternate.append(uti)
info["CFBundleURLTypes"] = [{
    "CFBundleURLName": info["CFBundleIdentifier"] + ".new",
    "CFBundleURLSchemes": ["nrr-new", "nrr-open"],
    "CFBundleTypeRole": "Editor",
}]
path.write_bytes(plistlib.dumps(info))
PYPLIST
    scripts/package-finder.sh "$app"
    scripts/package-quicklook.sh "$app"
    # Fail before signing if a stale executable or extension made it into the bundle.
    reported=$("$app/Contents/MacOS/$name" --cli --version)
    if [[ "$reported" != "$name $version" ]]; then
        echo "Expected $name $version but the CLI reported $reported" >&2
        exit 1
    fi
    build=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
    for plugin in NotepadRR NotepadRRPreview; do
        info="$app/Contents/PlugIns/$plugin.appex/Contents/Info.plist"
        [[ "$(plutil -extract CFBundleVersion raw "$info")" == "$build" ]]
        [[ "$(plutil -extract CFBundleShortVersionString raw "$info")" == "$marketing_version" ]]
        [[ "$(plutil -extract NRRReleaseVersion raw "$info")" == "$version" ]]
    done
fi
if [[ "${1:-}" == "--diagnostics" ]]; then
    # Benchmark results name the commit they belong to.
    commit=${NRR_COMMIT:-$(git describe --always --dirty --exclude '*' 2>/dev/null || echo unknown)}
    plutil -insert NRRCommit -string "$commit" "$app/Contents/Info.plist"
fi
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --options runtime "$app"
codesign --verify --deep --strict "$app"
echo "$app"
