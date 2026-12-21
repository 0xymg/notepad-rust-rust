"""Read-only check of the installed app and PlugInKit's preferred extension paths."""
import argparse
from pathlib import Path
import plistlib
import re
import subprocess
import sys


def matches(identifier, duplicates=False):
    flags = "-mDvv" if duplicates else "-mvv"
    result = subprocess.run(
        ["/usr/bin/pluginkit", flags, "-i", identifier],
        capture_output=True, text=True, timeout=15, check=True,
    )
    return result.stdout


def paths(output):
    return {Path(p).resolve() for p in re.findall(r"^\s*Path\s*=\s*(/.+?\.appex)\s*$", output, re.M)}


def check_extension(expected, identifier, marketing_version):
    preferred = matches(identifier)
    others = paths(matches(identifier, duplicates=True)) - {expected}
    for path in sorted(others):
        print(f"Additional registration for {identifier} at {path}")
    selected = paths(preferred)
    if selected != {expected}:
        print(f"Expected {expected}, found {', '.join(map(str, sorted(selected))) or 'no registration'}")
        if any(str(path).startswith("/Volumes/NotepadRR ") for path in selected):
            print("A NotepadRR installer is preferred. Eject the installer in Finder when safe, "
                  "open the installed app and run this check again.")
            if identifier.endswith(".finder"):
                print("If the menus are still missing, switch NotepadRR's File Provider "
                      "off and back on in Login Items & Extensions.")
        return False
    if re.search(r"^\s*-\s*" + re.escape(identifier) + r"(?=\s|\()", preferred, re.M):
        print(f"Disabled in System Settings — {identifier}")
        return False
    # PlugInKit can retain an old registration at the same path after an upgrade.
    versions = set(re.findall(r"^[ \t]*[+\-]?[ \t]*" + re.escape(identifier)
                              + r"[ \t]*\(([^)\n]+)\)", preferred, re.M))
    if versions and versions != {marketing_version}:
        print(f"Stale registration for {identifier}. Expected {marketing_version}, "
              f"found {', '.join(sorted(versions))}. Reopen the installed app and check again.")
        return False
    print(f"Preferred registration matches {expected}")
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", nargs="?", type=Path, default=Path("/Applications/NotepadRR.app"))
    parser.add_argument("--expect", nargs=2, metavar=("VERSION", "BUILD"),
                        help="Require a specific release and numeric bundle build")
    args = parser.parse_args()
    app = args.app.resolve()
    try:
        info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        version, build = info["NRRReleaseVersion"], info["CFBundleVersion"]
    except (OSError, KeyError, plistlib.InvalidFileException) as error:
        parser.error(f"Cannot read the installed NotepadRR version at {app} ({error})")
    if args.expect and args.expect != [version, build]:
        print(f"Expected NotepadRR {args.expect[0]} ({args.expect[1]}) at {app}, "
              f"found {version} ({build}). Check the installed copy.", file=sys.stderr)
        raise SystemExit(1)
    if re.match(r"^/Volumes/NotepadRR [0-9]+[.][0-9]+[.][0-9]+[^/]*/", str(app)) or (
            "AppTranslocation" in app.parts):
        print("This is a temporary copy. Check NotepadRR in Applications instead.", file=sys.stderr)
        raise SystemExit(1)
    verified = subprocess.run([sys.executable, Path(__file__).with_name("verify-bundle.py"),
                               app, version, build])
    if verified.returncode:
        raise SystemExit(verified.returncode)
    ok = True
    for name, suffix in (("NotepadRR", "finder"), ("NotepadRRPreview", "quicklook")):
        expected = (app / "Contents/PlugIns" / (name + ".appex")).resolve()
        try:
            ok &= check_extension(expected, "me.ymg.notepadrr." + suffix, version.split("-")[0])
        except (OSError, subprocess.SubprocessError) as error:
            detail = str(getattr(error, "stderr", None) or error).strip()
            print(f"Cannot query {suffix} in this session — {detail}")
            ok = False
    if not ok:
        raise SystemExit(1)
    print("Check Finder menus and Space preview separately in the graphical session.")


if __name__ == "__main__":
    main()
