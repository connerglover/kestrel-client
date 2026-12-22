"""Local synthetic fixtures only. Run python -B -m unittest tools.test_receipt."""

from hashlib import sha256
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import BadZipFile

from tools import build_cli, package_dev, verify_receipt


class ReceiptTests(unittest.TestCase):
    def setUp(self):
        output = package_dev.ROOT / "out"
        output.mkdir(exist_ok=True)
        package_dev.local_stat(output, directory=True)
        root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=output)))
        self.enterContext(patch.object(package_dev, "ROOT", root))
        self.report = root / "out/build-cli.json"
        self.report.parent.mkdir()
        self.archive = root / "test.zip"
        self.make_zip()
        self.lock = sha256(b"Cargo.lock").hexdigest()
        self.exe = sha256(b"kestrel.exe").hexdigest()
        self.write()

    def make_zip(self, profile="debug", replacements=None):
        for name, path in package_dev.payload(profile, None).items():
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_bytes((replacements or {}).get(name, name.encode()))
        with self.archive.open("w+b") as stream:
            package_dev.write_archive(stream, profile, None, {
                "revision": "a" * 40, "dirty": True, "source_sha256": "b" * 64,
            })

    def write(self, **changes):
        banner = "1.98.1 (123456789 2026-12-01)\r\n"
        receipt = {
            "format": 1, "status": "passed", "target": build_cli.HOST,
            "profile": "debug", "exe": build_cli.EXE, "recipe": build_cli.RECIPE,
            "rustc_vv": (f"rustc {banner}binary: rustc\r\ncommit-hash: {'a' * 40}\r\n"
                         f"commit-date: 2026-12-01\r\nhost: {build_cli.HOST}\r\n"
                         "release: 1.98.1\r\nLLVM version: 23.0.1\r\n"),
            "cargo_version": f"cargo {banner}", "cargo_exit": 0, "elapsed_ms": 10,
            "lock_sha256": self.lock, "lock_after_sha256": self.lock,
            "exe_sha256": self.exe, "exe_bytes": len(b"kestrel.exe"),
        }
        receipt.update(changes)
        self.report.write_bytes(json.dumps(receipt).encode())

    def test_matching_receipt_and_optional_independent_hashes(self):
        archive_hash = sha256(self.archive.read_bytes()).hexdigest()
        receipt_hash = sha256(self.report.read_bytes()).hexdigest()
        result = verify_receipt.verify(self.archive, archive_hash, receipt_hash)
        self.assertEqual(result, (archive_hash, receipt_hash, self.exe, self.lock))
        with self.assertRaisesRegex(ValueError, "ZIP SHA-256"):
            verify_receipt.verify(self.archive, "0" * 64)
        with self.assertRaisesRegex(ValueError, "receipt SHA-256"):
            verify_receipt.verify(self.archive, expected_receipt="0" * 64)

    def test_stale_artifact_and_changed_lock(self):
        for field in ("lock_sha256", "lock_after_sha256", "exe_sha256", "exe_bytes"):
            self.write(**{field: 1 if field == "exe_bytes" else "0" * 64})
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "Archived"):
                verify_receipt.verify(self.archive)

    def test_missing_receipt_hashes_are_not_inferred_from_the_zip(self):
        complete = json.loads(self.report.read_bytes())
        for field in ("lock_sha256", "lock_after_sha256", "exe_sha256", "exe_bytes"):
            with self.subTest(field=field):
                incomplete = complete.copy()
                del incomplete[field]
                self.report.write_bytes(json.dumps(incomplete).encode())
                with self.assertRaisesRegex(ValueError, "schema"):
                    verify_receipt.verify(self.archive)

    def test_valid_replacement_zip_with_another_cli_or_lock_fails(self):
        # A replacement can have a consistent internal manifest. Keep lengths
        # unchanged so only the hashes can distinguish these substitutions.
        for name in ("Cargo.lock", "kestrel.exe"):
            self.make_zip(replacements={name: b"x" * len(name)})
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Archived"):
                verify_receipt.verify(self.archive)

    def test_only_independent_zip_hash_binds_unrelated_payloads(self):
        expected = sha256(self.archive.read_bytes()).hexdigest()
        self.make_zip(replacements={"README.md": b"another readme"})
        self.assertNotEqual(verify_receipt.verify(self.archive)[0], expected)
        with self.assertRaisesRegex(ValueError, "ZIP SHA-256"):
            verify_receipt.verify(self.archive, expected=expected)

    def test_explicit_archived_receipt_does_not_read_live_receipt(self):
        archived = self.report.parent / "packages" / "saved receipt.json"
        archived.parent.mkdir()
        archived.write_bytes(self.report.read_bytes())
        expected = sha256(archived.read_bytes()).hexdigest()
        self.write(exe_sha256="0" * 64)
        with self.assertRaisesRegex(ValueError, "Archived"):
            verify_receipt.verify(self.archive)
        for path in (archived, str(archived), archived.relative_to(package_dev.ROOT)):
            result = verify_receipt.verify(self.archive, expected_receipt=expected, receipt_path=path)
            self.assertEqual(result[1:], (expected, self.exe, self.lock))
        self.write()
        archived.write_bytes(archived.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "receipt SHA-256"):
            verify_receipt.verify(self.archive, expected_receipt=expected, receipt_path=archived)
        archived.unlink()
        with self.assertRaises(FileNotFoundError):
            verify_receipt.verify(self.archive, receipt_path=archived)

    def test_explicit_receipt_must_be_local_json_under_output(self):
        outside = self.archive.with_name("outside.json")
        wrong_suffix = self.report.with_suffix(".txt")
        for path in (outside, wrong_suffix):
            path.write_bytes(self.report.read_bytes())
        for path in (outside, wrong_suffix, "out/../out/build-cli.json", "out/build-cli.json:alias"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                verify_receipt.verify(self.archive, receipt_path=path)

    def test_wrong_build_or_incomplete_result(self):
        for field, value in (
            ("status", "running"), ("status", "failed"), ("format", True),
            ("target", "aarch64-pc-windows-msvc"), ("profile", "release"),
            ("exe", "target/debug/kestrel-replay.exe"), ("recipe", ["cargo", "build"]),
            ("rustc_vv", "invalid"), ("cargo_version", ""), ("cargo_exit", 1),
            ("cargo_exit", False), ("elapsed_ms", -1), ("unexpected", None),
        ):
            self.write(**{field: value})
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                verify_receipt.verify(self.archive)
        self.write()
        self.make_zip("release")
        with self.assertRaisesRegex(ValueError, "profiles differ"):
            verify_receipt.verify(self.archive)

    def test_missing_corrupt_duplicate_and_oversized_receipts(self):
        self.report.unlink()
        with self.assertRaises(FileNotFoundError):
            verify_receipt.verify(self.archive)
        for data in (b"{", b'{"format":1,"format":1}', b" " * (verify_receipt.MAX_RECEIPT + 1)):
            self.report.write_bytes(data)
            with self.assertRaises(ValueError):
                verify_receipt.verify(self.archive)

    def test_matching_manifest_cannot_hide_damaged_archive(self):
        original = self.archive.read_bytes()
        self.archive.write_bytes(original.replace(b"kestrel.exe", b"kestrel.bad", 1))
        with self.assertRaises((ValueError, BadZipFile)):
            verify_receipt.verify(self.archive)
