"""Test and install a local Developer ID build over an existing NotepadRR installation."""
import argparse
import os
from pathlib import Path
import plistlib
import re
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
APP = Path("/Applications/NotepadRR.app")
PLUGINS = (("Finder", "NotepadRR"), ("QuickLook", "NotepadRRPreview"))


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def output(*args):
    return subprocess.check_output(args, text=True, stderr=subprocess.STDOUT).strip()


def versions(app):
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    return info["NRRReleaseVersion"], info["CFBundleVersion"]


def verify(app, version, team=None):
    cmd = ["python3", "scripts/verify-bundle.py", app, *version]
    if team:
        cmd.extend(["--team", team])
    run(*cmd)


def signer():
    meta = output("codesign", "-dv", "--verbose=4", APP)
    team = re.search(r"^TeamIdentifier=([A-Z0-9]{10})$", meta, re.M)
    if not team:
        raise SystemExit("Expected an existing Developer ID installation.")
    team = team.group(1)
    identities = output("security", "find-identity", "-v", "-p", "codesigning")
    matches = re.findall(r'([A-Fa-f0-9]{40}) "Developer ID Application: [^"]+ \(' + team + r'\)"', identities)
    if len(matches) != 1:
        raise SystemExit(f"Expected one Developer ID Application identity for {team}.")
    return team, matches[0]


def sign(app, identity):
    cmd = ["codesign", "--force", "--timestamp", "--options", "runtime", "--sign", identity]
    for folder, name in PLUGINS:
        run(*cmd, "--entitlements", f"mac/{folder}/Extension.entitlements",
            app / f"Contents/PlugIns/{name}.appex")
    run(*cmd, app)


def backup(old, team, work):
    directory = ROOT / "dist/local-backups"
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=directory, prefix=f"NotepadRR-{old[0]}-{old[1]}-",
                                     suffix=".zip", delete=False) as file:
        archive = Path(file.name)
    run("ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", APP, archive)
    run("ditto", "-x", "-k", archive, work / "restore")
    restored = work / "restore" / APP.name
    verify(restored, old, team)
    run("diff", "-qr", APP, restored)
    print("Verified backup", archive, flush=True)


def check_installed(helper, new):
    lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
    run(lsregister, "-f", APP)
    for _, name in PLUGINS:
        run("/usr/bin/pluginkit", "-a", APP / f"Contents/PlugIns/{name}.appex")
    exe = APP / "Contents/MacOS/NotepadRR"
    link = Path.home() / ".local/bin/nrr"
    if not link.is_symlink() and not link.exists():
        run(exe, "--cli", "--install")
    if link.resolve() != exe or output(link, "--version") != f"NotepadRR {new[0]}":
        raise SystemExit("Check ~/.local/bin/nrr. No unrelated command was overwritten.")
    run(link, stdin=subprocess.DEVNULL)
    run(helper, "check", APP)
    for attempt in range(5):
        result = subprocess.run(["python3", "scripts/check-installation.py", "--expect", *new],
                                capture_output=True, text=True)
        if not result.returncode:
            print(result.stdout)
            return
        if attempt != 4:
            time.sleep(2)
    raise SystemExit(result.stdout + result.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepared-app", type=Path, help="Use an already tested local release bundle")
    args = parser.parse_args()
    os.chdir(ROOT)
    if APP.is_symlink() or not APP.is_dir():
        parser.error(f"Expected an installed app directory at {APP}")
    team, identity = signer()
    old = versions(APP)
    verify(APP, old, team)
    if args.prepared_app:
        source = args.prepared_app.resolve()
    else:
        run("scripts/gpui.sh", "test", "--locked", "--features", "diagnostics")
        run("scripts/package-gpui.sh")
        source = ROOT / "dist/gpui" / APP.name
    if ROOT not in source.parents or source.name != APP.name:
        parser.error("Use a local project bundle.")
    new = versions(source)
    if int(new[1]) < int(old[1]):
        parser.error("Refusing a build downgrade.")
    verify(source, new)
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="install-") as tmp:
        work = Path(tmp)
        helper = work / "local-app"
        run("xcrun", "clang", "-Os", "-Wall", "-Wextra", "-Werror", "-fobjc-arc",
            "-mmacosx-version-min=14.0", "-framework", "AppKit", "-framework",
            "UniformTypeIdentifiers", "scripts/local-app.m", "-o", helper)
        env = dict(os.environ, NRR_TEST_APP=str(source))
        for test in ("cli", "quicklook", "finder"):
            run("bash", f"scripts/test-{test}.sh", env=env)
        with tempfile.TemporaryDirectory(dir=APP.parent, prefix=".nrr-install-") as stage:
            candidate = Path(stage) / APP.name
            run("ditto", source, candidate)
            sign(candidate, identity)
            verify(candidate, new, team)
            backup(old, team, work)
            print("Requesting a normal quit. Finish any save dialogs in NotepadRR.", flush=True)
            run(helper, "quit", APP)
            run("diff", "-qr", APP, work / "restore" / APP.name)
            run(helper, "swap", APP, candidate)
            try:
                verify(APP, new, team)
                run("bash", "scripts/test-cli.sh", env=dict(os.environ, NRR_TEST_APP=str(APP)))
            except BaseException:
                run(helper, "swap", APP, candidate)
                raise
        print("Installed", APP, *new, flush=True)
        check_installed(helper, new)
        print("Verified local installation", *new, flush=True)


if __name__ == "__main__":
    main()
