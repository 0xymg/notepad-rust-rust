"""Simulate installation changes without modifying the Mac's extension database."""
import contextlib
import importlib.util
import io
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("installation", Path(__file__).with_name("check-installation.py"))
installation = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installation)

APP = Path("/Applications/NotepadRR.app")
INSTALLER = Path("/Volumes/NotepadRR 0.9.52 (73)/NotepadRR.app")


def registration(identifier, app=APP, version="0.9.52", state="+"):
    name = "NotepadRR" if identifier.endswith(".finder") else "NotepadRRPreview"
    return f"{state} {identifier}({version})\n    Path = {app}/Contents/PlugIns/{name}.appex\n"


class InstallationTests(unittest.TestCase):
    def check(self, **options):
        identifier = "me.ymg.notepadrr.finder"
        preferred = registration(identifier, **options)
        expected = APP / "Contents/PlugIns/NotepadRR.appex"
        output = io.StringIO()
        with patch.object(installation, "matches", side_effect=[preferred, preferred + registration(identifier, INSTALLER)]), \
                contextlib.redirect_stdout(output):
            ok = installation.check_extension(expected, identifier, "0.9.52")
        return ok, output.getvalue()

    def test_duplicate_installer_is_informational(self):
        ok, report = self.check()
        self.assertTrue(ok)
        self.assertIn("Additional registration", report)

    def test_preferred_installer_fails(self):
        ok, report = self.check(app=INSTALLER)
        self.assertFalse(ok)
        self.assertIn("Eject", report)

    def test_disabled_fails(self):
        ok, report = self.check(state="-")
        self.assertFalse(ok)
        self.assertIn("Disabled", report)

    def test_old_version_at_same_path_fails(self):
        ok, report = self.check(version="0.9.47")
        self.assertFalse(ok)
        self.assertIn("Stale registration", report)

    def test_exact_release_and_build_including_candidate(self):
        with tempfile.TemporaryDirectory() as root:
            app = Path(root) / "NotepadRR.app"
            (app / "Contents").mkdir(parents=True)
            (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
                "NRRReleaseVersion": "1.0.0-rc.2", "CFBundleVersion": "74",
            }))
            for version, build in [("1.0.0-rc.1", "74"), ("1.0.0-rc.2", "73")]:
                with patch.object(sys, "argv", ["check", str(app), "--expect", version, build]), \
                        patch.object(subprocess, "run") as verify, contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaises(SystemExit) as failure:
                        installation.main()
                    self.assertEqual(failure.exception.code, 1)
                    verify.assert_not_called()
            with patch.object(sys, "argv", ["check", str(app), "--expect", "1.0.0-rc.2", "74"]), \
                    patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0)), \
                    patch.object(installation, "matches", side_effect=lambda identifier, **kw:
                                 registration(identifier, app, "1.0.0")), contextlib.redirect_stdout(io.StringIO()):
                installation.main()


if __name__ == "__main__":
    unittest.main()
