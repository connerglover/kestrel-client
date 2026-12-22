"""Portable recovery preflight checks. No native processes or jobs run."""
from contextlib import redirect_stderr
from hashlib import sha256
from io import StringIO
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools import recover_off, test_verify_dev


class RecoveryGates(unittest.TestCase):
    def setUp(self):
        out = recover_off.PROJECT / "out"
        out.mkdir(exist_ok=True)
        recover_off.smoke_cli.package_dev.local_stat(out, directory=True)
        root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=out)))
        self.archive = root / "out/packages/fixture.zip"
        self.archive.parent.mkdir(parents=True)
        self.fixture = test_verify_dev.VerifyTests().fixture
        self.archive.write_bytes(self.fixture())
        self.enterContext(patch.object(recover_off, "PROJECT", root))
        self.enterContext(patch.object(recover_off, "os", SimpleNamespace(name="nt")))
        self.extract = self.enterContext(patch.object(recover_off.smoke_cli, "extract"))
        self.jobs = self.enterContext(patch.object(recover_off, "jobs", create=True))
        self.check = self.enterContext(patch.object(recover_off, "check"))

    def rejected(self, message, digest=None):
        stderr = StringIO()
        args = ["recover_off.py", str(self.archive), "--sha256",
                digest or sha256(self.archive.read_bytes()).hexdigest()]
        with patch.object(sys, "argv", args), redirect_stderr(stderr), self.assertRaises(SystemExit) as err:
            recover_off.main()
        self.assertEqual(err.exception.code, 1)
        self.assertIn(message, stderr.getvalue())
        self.check.assert_not_called()
        self.jobs.observe.assert_not_called()
        self.jobs.launch_job.assert_not_called()

    def test_wrong_digest_blocks_extraction(self):
        self.rejected("Expected ZIP SHA-256 differs", "0" * 64)
        self.extract.assert_not_called()

    def test_matching_archive_digest_does_not_hide_payload_mismatch(self):
        def corrupt(doc):
            doc["files"]["kestrel.exe"]["sha256"] = "0" * 64

        self.archive.write_bytes(self.fixture(edit=corrupt))
        self.rejected("SHA-256 mismatch for kestrel.exe")
        self.extract.assert_not_called()

    def test_archive_outside_packages_is_refused(self):
        self.archive = self.archive.rename(self.archive.parent.parent / "fixture.zip")
        self.rejected("require local out/packages ZIP")
        self.extract.assert_not_called()

    def test_pin_failure_uses_verified_digest_and_records_no_success(self):
        work = self.archive.parent.parent / "work"
        work.mkdir()
        self.extract.return_value = work
        # The extracted manifest is mutable and must not supply the expected pin.
        (work / "manifest.json").write_bytes(b"{}")
        self.jobs.pinned_executable.side_effect = ValueError("pin mismatch")
        self.rejected("pin mismatch")
        expected = sha256(b"fixture-kestrel.exe").hexdigest()
        self.jobs.pinned_executable.assert_called_once_with(work / "kestrel.exe", expected)
        report = json.loads((work / "recovery-off.json").read_bytes())
        self.assertIs(report["passed"], False)
        self.assertEqual(report["commands"], [])
