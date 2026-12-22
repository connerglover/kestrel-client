"""Synthetic receipt checks. Run python -B -m unittest tools.test_build_cli."""

from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools import build_cli as cli


RUSTC = (
    b"rustc 1.98.1 (012345678 2026-12-01)\r\nbinary: rustc\r\n"
    b"commit-hash: " + b"a" * 40 + b"\r\ncommit-date: 2026-12-01\r\n"
    b"host: x86_64-pc-windows-msvc\r\nrelease: 1.98.1\r\nLLVM version: 23.1.0\r\n"
)
CARGO = b"cargo 1.98.1 (123456789 2026-12-01)\n"


class BuildTests(unittest.TestCase):
    def setUp(self):
        out = cli.package.ROOT / "out"
        out.mkdir(exist_ok=True)
        cli.package.local_stat(out, directory=True)
        temp = self.enterContext(tempfile.TemporaryDirectory(dir=out))
        self.root = Path(temp)
        self.enterContext(patch.object(cli.package, "ROOT", self.root))
        self.enterContext(patch.dict(os.environ, {"CARGO_REGISTRY_TOKEN": "secret-fixture"}))
        self.lock = self.root / "Cargo.lock"
        self.lock.write_bytes(b"fixture-lock")
        self.exe = self.root / "target/debug/kestrel.exe"
        self.exe.parent.mkdir(parents=True)
        self.exe.write_bytes(b"fixture-cli")
        self.receipt = self.root / "out/build-cli.json"
        self.versions = self.enterContext(patch.object(subprocess, "check_output"))
        self.versions.side_effect = [RUSTC, CARGO]
        self.run = self.enterContext(patch.object(subprocess, "run"))
        self.run.return_value = self.result()

    def result(self, code=0, path=None):
        msg = {"reason": "compiler-artifact", "target": {"name": "kestrel", "kind": ["bin"]},
               "executable": str(path or self.exe), "private": "secret-fixture"}
        return subprocess.CompletedProcess(cli.RECIPE, code, json.dumps(msg).encode())

    def build(self, expected):
        receipt = cli.build()
        text = self.receipt.read_text(encoding="utf-8")
        self.assertEqual(receipt, json.loads(text))
        self.assertEqual(receipt["status"], expected)
        self.assertNotIn("secret-fixture", text)
        self.assertNotIn(str(self.root).replace("\\", "\\\\"), text)
        if expected == "failed":
            self.assertNotIn("exe_sha256", receipt)
        return receipt

    def test_exact_build_and_private_receipt(self):
        receipt = self.build("passed")
        self.assertEqual([c.args[0] for c in self.versions.call_args_list],
                         [["rustc", "-Vv"], ["cargo", "--version"]])
        self.assertEqual(self.run.call_args.args[0], [
            "cargo", "build", "--locked", "--offline", "--package", "kestrel-cli",
            "--bin", "kestrel", "--profile", "dev", "--target-dir", "target",
            "--message-format=json-render-diagnostics",
        ])
        self.assertEqual(receipt["recipe"], self.run.call_args.args[0])
        self.assertEqual(receipt["rustc_vv"], RUSTC.decode())
        self.assertEqual(receipt["cargo_version"], CARGO.decode())
        self.assertEqual(receipt["lock_sha256"], sha256(b"fixture-lock").hexdigest())
        self.assertEqual(receipt["lock_after_sha256"], receipt["lock_sha256"])
        self.assertEqual(receipt["exe_sha256"], sha256(b"fixture-cli").hexdigest())
        self.assertEqual(receipt["exe_bytes"], len(b"fixture-cli"))

    def test_changed_lock_suppresses_executable(self):
        def mutate(*args, **kwargs):
            self.lock.write_bytes(b"different")
            return self.result()
        self.run.side_effect = mutate
        receipt = self.build("failed")
        self.assertEqual(receipt["failure"], "lock_changed")
        self.assertNotEqual(receipt["lock_sha256"], receipt["lock_after_sha256"])

    def test_stale_success_is_invalidated_before_cargo(self):
        cli.publish({"status": "passed", "exe_sha256": "old"})

        def fail(*args, **kwargs):
            self.assertEqual(json.loads(self.receipt.read_text())["status"], "running")
            return self.result(101)
        self.run.side_effect = fail
        self.assertEqual(self.build("failed")["cargo_exit"], 101)

    def test_rejects_wrong_host_and_unexpected_version_fields(self):
        for version in (RUSTC.replace(b"msvc", b"gnu"), RUSTC + b"C:\\secret-fixture\n"):
            self.versions.side_effect = [version]
            self.assertEqual(self.build("failed")["failure"], "rustc_host_or_version")
        self.versions.side_effect = [RUSTC, CARGO + b"/tmp/secret-fixture"]
        self.assertEqual(self.build("failed")["failure"], "cargo_version")
        self.run.assert_not_called()

    def test_unconfirmed_artifact_cannot_reuse_old_exe(self):
        for output in (b"", b"not json", self.result(path=self.root / "other.exe").stdout):
            self.versions.side_effect = [RUSTC, CARGO]
            self.run.return_value = subprocess.CompletedProcess(cli.RECIPE, 0, output)
            self.assertEqual(self.build("failed")["failure"], "cli_artifact")

    def test_worker_limits_library_is_not_a_second_cli_artifact(self):
        library = {
            "reason": "compiler-artifact",
            "target": {"kind": ["lib"], "name": "kestrel_worker_limits"},
            "manifest_path": str(self.root / "crates/worker-limits/Cargo.toml"),
            "filenames": [str(self.exe.parent / "deps/libkestrel_worker_limits-fixture.rlib")],
            "executable": None,
        }
        result = self.result()
        result.stdout = json.dumps(library).encode() + b"\n" + result.stdout
        self.run.return_value = result
        self.assertEqual(self.build("passed")["exe_sha256"], sha256(b"fixture-cli").hexdigest())
        self.assertFalse(cli.confirmed_cli(json.dumps(library).encode()))

        library["executable"] = str(self.exe.with_name("kestrel-worker-limits.exe"))
        self.assertFalse(cli.confirmed_cli(json.dumps(library).encode() + b"\n" + result.stdout))

    def test_missing_or_empty_artifact_is_not_success(self):
        self.exe.write_bytes(b"")
        self.assertEqual(self.build("failed")["failure"], "cli_artifact")
        self.exe.unlink()
        self.versions.side_effect = [RUSTC, CARGO]
        self.assertEqual(self.build("failed")["failure"], "cli_artifact")

    def test_failure_does_not_publish_environment_or_error_paths(self):
        self.versions.side_effect = FileNotFoundError(str(self.root / "secret-fixture"))
        self.assertEqual(self.build("failed")["failure"], "rustc_host_or_version")
        self.run.assert_not_called()

    def test_failed_replace_keeps_last_receipt_intact(self):
        cli.publish({"status": "running"})
        with patch.object(Path, "replace", side_effect=OSError):
            with self.assertRaises(OSError):
                cli.publish({"status": "passed"})
        self.assertEqual(json.loads(self.receipt.read_text()), {"status": "running"})
        self.assertEqual(list(self.receipt.parent.iterdir()), [self.receipt])

    def test_archived_receipt_survives_later_default_build(self):
        archive = self.root / "out/packages/build 01.json"
        report = cli.build("out/packages/build 01.json")
        self.assertEqual(report["status"], "passed")
        saved = archive.read_bytes()
        self.assertEqual(saved, self.receipt.read_bytes())
        self.versions.side_effect = [RUSTC, CARGO]
        self.run.return_value = self.result(101)
        other = archive.with_name("build-02.json")
        self.assertEqual(cli.build(other)["status"], "failed")
        self.assertEqual(other.read_bytes(), self.receipt.read_bytes())
        self.assertEqual(archive.read_bytes(), saved)

    def test_unsafe_receipt_paths_refused_before_build(self):
        self.assertEqual(cli.receipt_path("out/build-cli.json"), self.receipt)
        self.assertEqual(cli.receipt_path(self.receipt), self.receipt)
        for path in ("outside.json", "out/../escape.json", "out/folder/../escape.json",
                     "out/cli.txt", "out/build-cli.json", "out/Build-CLI.json",
                     "out/CON.json", "out/com¹.json", "out/name./receipt.json",
                     "out/notices.txt:alternate.json", "out/RECEIP~1.json"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                cli.build(path)
        self.assertFalse(self.receipt.parent.exists())
        self.versions.assert_not_called()
        self.run.assert_not_called()

    def test_redirected_receipt_parent_refused(self):
        original = Path.lstat

        def redirected(path):
            if path == self.receipt.parent:
                return SimpleNamespace(st_mode=stat.S_IFDIR,
                                       st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT)
            return original(path)

        with patch.object(Path, "lstat", redirected):
            with self.assertRaisesRegex(ValueError, "Redirected"):
                cli.build("out/sub/report.json")
        self.versions.assert_not_called()
        self.run.assert_not_called()

    def test_existing_archive_preserved_before_build(self):
        cli.publish({"status": "previous"})
        path = self.receipt.with_name("existing.json")
        path.write_bytes(b"do not replace")
        with self.assertRaises(FileExistsError):
            cli.build(path)
        self.assertEqual(path.read_bytes(), b"do not replace")
        self.assertEqual(json.loads(self.receipt.read_bytes()), {"status": "previous"})
        self.versions.assert_not_called()
        self.run.assert_not_called()

    def test_new_competing_receipt_survives_late_collision(self):
        archive = self.root / "out/saved/report.json"

        def compete(*args, **kwargs):
            self.assertFalse(archive.exists())
            archive.write_bytes(b"other writer")
            return self.result()

        self.run.side_effect = compete
        with self.assertRaises(FileExistsError):
            cli.build(archive)
        self.assertEqual(archive.read_bytes(), b"other writer")
        self.assertEqual(list(archive.parent.iterdir()), [archive])
        self.assertEqual(json.loads(self.receipt.read_bytes())["status"], "passed")
