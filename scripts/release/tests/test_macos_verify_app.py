"""#55: verifica las decisiones de release sin un llavero ni servicios de Apple."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "macos-verify-app.sh"


class VerifyAppTest(unittest.TestCase):
    def verify(self, signed, notarized, fail=""):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "calls"
            for name in ("codesign", "xcrun", "spctl"):
                mock = Path(tmp) / name
                mock.write_text(
                    '#!/bin/sh\n'
                    'echo "${0##*/} $*" >> "$LOG"\n'
                    'if [ "$1" = "-dv" ]; then echo "$INFO" >&2; fi\n'
                    '[ "${0##*/}" != "$FAIL" ]\n'
                )
                mock.chmod(0o755)
            result = subprocess.run(
                ["bash", SCRIPT, "Arka Git.app"],
                env={
                    "PATH": tmp + os.pathsep + os.defpath, "LOG": str(log),
                    "ARKA_MAC_SIGN": str(int(signed)),
                    "ARKA_NOTARIZE": str(int(notarized)), "FAIL": fail,
                    "INFO": "Authority=Developer ID Application: Test" if signed else "Signature=adhoc",
                }, check=False,
            )
            return result.returncode, log.read_text() if log.exists() else ""

    def test_notarized_app_requires_ticket_and_gatekeeper(self):
        status, calls = self.verify(True, True)
        self.assertEqual(status, 0)
        self.assertIn("xcrun stapler validate Arka Git.app", calls)
        self.assertIn("spctl --assess --type execute", calls)
        for fail in ("xcrun", "spctl"):
            self.assertNotEqual(self.verify(True, True, fail)[0], 0)

    def test_signature_only_modes(self):
        for signed in (True, False):
            status, calls = self.verify(signed, False)
            self.assertEqual(status, 0)
            self.assertIn("codesign --verify", calls)
            self.assertNotIn("xcrun", calls)
            self.assertNotIn("spctl", calls)


if __name__ == "__main__":
    unittest.main()
