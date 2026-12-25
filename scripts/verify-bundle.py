"""Verify the assembled or mounted NotepadRR bundle without launching it."""
import argparse
from pathlib import Path
import plistlib
import re
import subprocess


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def architecture(path):
    return subprocess.check_output(["lipo", "-archs", path / "Contents" / "MacOS" / path.stem], text=True).strip()


def verify(path, identifier, extension, args):
    root = path / "Contents"
    info = plistlib.loads((root / "Info.plist").read_bytes())
    for key, expected in {
        "CFBundleIdentifier": identifier,
        "CFBundleVersion": args.build,
        "CFBundleShortVersionString": args.version.split("-")[0],
        "NRRReleaseVersion": args.version,
        "CFBundlePackageType": "XPC!" if extension else "APPL",
        "CFBundleExecutable": path.stem,
    }.items():
        require(info.get(key) == expected, f"{path} expected {key} = {expected}")
    require(architecture(path) == args.arch, f"{path} was not built for {args.arch}")
    subprocess.run(["codesign", "--verify", "--strict", path], check=True)
    metadata = subprocess.check_output(["codesign", "-dv", "--verbose=4", path],
                                       stderr=subprocess.STDOUT, text=True)
    require(f"Identifier={identifier}" in metadata.splitlines() and
            re.search(r"^CodeDirectory .*flags=.*runtime", metadata, re.M),
            f"Check signing identifier and hardened runtime on {path}")
    if args.team:
        require(f"TeamIdentifier={args.team}" in metadata.splitlines() and
                re.search(r"^Authority=Developer ID Application:", metadata, re.M) and
                re.search(r"^Timestamp=.+", metadata, re.M),
                f"Expected timestamped Developer ID signature for {args.team} on {path}")
    entitlements = subprocess.check_output(["codesign", "-d", "--entitlements", "-", "--xml", path],
                                            stderr=subprocess.DEVNULL)
    actual = plistlib.loads(entitlements) if entitlements else {}
    expected = {}
    if extension:
        folder, point = extension
        require(info["NSExtension"]["NSExtensionPointIdentifier"] == point,
                f"Unexpected extension point on {path}")
        source = Path(__file__).resolve().parents[1] / "mac" / folder / "Extension.entitlements"
        expected = plistlib.loads(source.read_bytes())
    require(actual == expected, f"Unexpected entitlements on {path}")
    print(f"Verified {identifier} {args.version} ({args.build})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    parser.add_argument("version")
    parser.add_argument("build")
    parser.add_argument("--team")
    parser.add_argument("--arch", choices=("arm64", "x86_64"), help="processor to expect instead of the one of the app")
    args = parser.parse_args()
    args.arch = args.arch or architecture(args.app)
    require(args.arch in ("arm64", "x86_64"), f"Unexpected architecture {args.arch} in {args.app}")
    base = "me.ymg.notepadrr"
    plugins = args.app / "Contents" / "PlugIns"
    require({p.name for p in plugins.iterdir()} == {"NotepadRR.appex", "NotepadRRPreview.appex"},
            "Expected exactly the Finder and Quick Look extensions")
    subprocess.run(["codesign", "--verify", "--deep", "--strict", args.app], check=True)
    verify(args.app, base, None, args)
    verify(plugins / "NotepadRR.appex", base + ".finder", ("Finder", "com.apple.FinderSync"), args)
    verify(plugins / "NotepadRRPreview.appex", base + ".quicklook",
           ("QuickLook", "com.apple.quicklook.preview"), args)


if __name__ == "__main__":
    main()
