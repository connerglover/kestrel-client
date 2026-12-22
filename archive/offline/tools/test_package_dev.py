"""Offline synthetic archive checks. Run python -B -m unittest tools.test_package_dev."""

from contextlib import redirect_stdout
from hashlib import sha256
from io import BytesIO, StringIO
import json
from pathlib import Path
import stat
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from tools import package_dev as package


class PackageTests(unittest.TestCase):
    texts = {
        "Cargo.lock", "README.md", "LICENSE", "LICENSES/Apache-2.0.txt",
        "LICENSES/CC-BY-SA-4.0.txt", "LICENSES/GPL-3.0-only.txt", "LICENSES/MIT.txt",
    }

    def setUp(self):
        output = package.ROOT / "out"
        output.mkdir(exist_ok=True)
        package.local_stat(output, directory=True)
        tmp = tempfile.TemporaryDirectory(dir=output)
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.enterContext(patch.object(package, "ROOT", self.root))
        for name in self.texts | {"target/debug/kestrel.exe", "target/release/kestrel.exe",
                                  "out/notices.txt"}:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
        self.checkout = {"revision": "a" * 40, "dirty": True, "source_sha256": "b" * 64}
        self.notices = self.root / "out/notices.txt"
        self.report = (
            "Kestrel third-party notices\n"
            "Target: x86_64-pc-windows-msvc (kestrel-cli, default features, normal and build dependencies)\n"
            f"Cargo.lock SHA-256: {sha256(b'Cargo.lock').hexdigest()}\n"
            "External packages: 1\n"
            "Scope: crate root notices, notice directories and declared license files.\n"
            "Review vendored material, assets, native components and the final distribution separately.\n"
            "Packages requiring review: 1\n"
            "fixture 1.0.0 — check copyright attribution\n"
            f"\n{'=' * 72}\nfixture 1.0.0\nDeclared license: MIT\n"
            f"Cargo.lock checksum: {'a' * 64}\n\n--- LICENSE ---\nFixture text\n"
        ).encode()
        self.notices.write_bytes(self.report)

    def bundle(self, profile="debug", notices=None):
        stream = BytesIO()
        package.write_archive(stream, profile, notices, self.checkout)
        return stream.getvalue()

    def test_stale_notices_leave_no_package(self):
        (self.root / "Cargo.lock").write_bytes(b"new lock bytes")
        with patch.object(package, "checkout", return_value=self.checkout):
            with self.assertRaisesRegex(ValueError, "Stale notices"):
                package.stage("debug", "out/notices.txt")
        self.assertEqual(list((self.root / "out/packages").iterdir()), [])

    def test_wrong_notice_scope_or_malformed_header_fails(self):
        for old, new in (
            (b"kestrel-cli", b"kestrel-game"),
            (b"x86_64-pc-windows-msvc", b"x86_64-unknown-linux-gnu"),
            (b"normal and build dependencies", b"including build and dev dependencies"),
            (b"External packages: 1", b"External packages: 01"),
            (b"requiring review: 1", b"requiring review: 2"),
            (b"requiring review: 1", b"requiring review: -1"),
            (b"Scope: crate", b"Scope: other"),
            (b"\n", b"\r\n"),
        ):
            with self.subTest(old=old, new=new):
                self.notices.write_bytes(self.report.replace(old, new))
                with self.assertRaises(ValueError):
                    self.bundle(notices="out/notices.txt")

    def test_review_count_reported_without_changing_manifest_format(self):
        for flagged in (0, 1):
            report = self.report.replace(b"review: 1", f"review: {flagged}".encode())
            if not flagged:
                report = report.replace("fixture 1.0.0 — check copyright attribution\n".encode(), b"")
            self.notices.write_bytes(report)
            output = StringIO()
            with patch.object(package, "checkout", return_value=self.checkout), redirect_stdout(output):
                package.stage("debug", "out/notices.txt")
            self.assertIn(f"flagged {flagged} of 1 dependencies for manual review", output.getvalue())
            with ZipFile(BytesIO(self.bundle(notices="out/notices.txt"))) as archive:
                self.assertEqual(archive.read("NOTICES.txt"), report)
                manifest = json.loads(archive.read("manifest.json"))
                self.assertEqual(manifest["format"], 1)
                self.assertTrue(manifest["external_notices_included"])

    def test_bad_notice_bodies_fail_during_staging(self):
        for report in (self.report.split(b"fixture")[0], self.report + b"\x00\n",
                       self.report + b"\xff\n", self.report.replace(b"Fixture text", b"")):
            self.notices.write_bytes(report)
            with self.assertRaises(ValueError):
                self.bundle(notices=package.NOTICES)

    def test_verifier_size_limits_apply_before_publication(self):
        for name in ("README.md", "kestrel.exe", "manifest.json", "NOTICES.txt"):
            with self.subTest(name=name), patch.dict(package.LIMITS, {name: 1}):
                with self.assertRaisesRegex(ValueError, "verification limit"):
                    self.bundle(notices=package.NOTICES)
        with patch.object(package, "MAX_ARCHIVE", 1), self.assertRaises(ValueError):
            self.bundle()

    def test_only_exact_payload_even_with_adjacent_artifacts(self):
        before = self.bundle()
        for name in ("LICENSES/secret.txt", "LICENSES/source.java", "out/frame.png",
                     "target/debug/kestrel-replay.exe", "target/debug/asset.jar",
                     "target/debug/kestrel-worker-limits.exe",
                     "target/debug/libkestrel_worker_limits.rlib"):
            (self.root / name).write_bytes(b"unrelated input")
        self.assertEqual(before, self.bundle())
        for profile, notices in (("debug", None), ("release", "out/notices.txt")):
            with ZipFile(BytesIO(self.bundle(profile, notices))) as archive:
                expected = self.texts | {"kestrel.exe"}
                if notices:
                    expected.add("NOTICES.txt")
                self.assertEqual(set(archive.namelist()), expected | {"manifest.json"})
                self.assertEqual(set(json.loads(archive.read("manifest.json"))["files"]), expected)
                self.assertEqual(archive.read("kestrel.exe"), f"target/{profile}/kestrel.exe".encode())

    def test_worker_limits_sources_affect_checkout_digest_but_stay_outside_zip(self):
        crate = self.root / "crates/worker-limits"
        (crate / "src").mkdir(parents=True)
        manifest = crate / "Cargo.toml"
        source = crate / "src/lib.rs"
        manifest.write_bytes(b'[package]\nname = "kestrel-worker-limits"\n')
        source.write_bytes(b"// private fixture version 1")
        # Simulate an untracked workspace member before the next commit.
        names = b"crates/worker-limits/src/lib.rs\0Cargo.lock\0crates/worker-limits/Cargo.toml\0"
        replies = [b"a" * 40, b"?? crates/worker-limits/src/lib.rs\0", names]
        with patch.object(package, "git", side_effect=replies * 3) as git:
            original = package.checkout()
            source.write_bytes(b"// private fixture version 2")
            changed = package.checkout()
            manifest.write_bytes(manifest.read_bytes() + b"publish = false\n")
            current = package.checkout()
        self.assertIn("--others", git.call_args.args)
        self.assertTrue(original["dirty"])
        self.assertEqual(len({s["source_sha256"] for s in (original, changed, current)}), 3)
        self.checkout = current
        with ZipFile(BytesIO(self.bundle())) as archive:
            self.assertEqual(set(archive.namelist()), self.texts | {"kestrel.exe", "manifest.json"})
            recorded = json.loads(archive.read("manifest.json"))["checkout_at_packaging"]
            self.assertEqual(recorded, current)

    def test_worker_limits_edit_during_staging_prevents_publication(self):
        source = self.root / "crates/worker-limits/src/lib.rs"
        source.parent.mkdir(parents=True)
        source.write_bytes(b"// original")
        replies = [b"a" * 40, b"dirty", b"crates/worker-limits/src/lib.rs\0"]
        write_archive = package.write_archive

        def edit_after_write(*args):
            counts = write_archive(*args)
            source.write_bytes(b"// modified")
            return counts

        with patch.object(package, "git", side_effect=replies * 2), \
                patch.object(package, "write_archive", side_effect=edit_after_write), \
                self.assertRaisesRegex(ValueError, "Checkout changed"):
            package.stage("debug", None)
        self.assertEqual(list((self.root / "out/packages").iterdir()), [])

    def test_only_fixed_profile_and_notices(self):
        for args in (("../out", None), ("debug", "README.md"), ("release", "../secret.txt")):
            with self.assertRaises(ValueError):
                self.bundle(*args)

    def test_missing_required_text_fails(self):
        (self.root / "LICENSES/MIT.txt").unlink()
        with self.assertRaises(FileNotFoundError):
            self.bundle()

    def test_replay_alias_fails(self):
        cli = self.root / "target/debug/kestrel.exe"
        replay = cli.with_name("kestrel-replay.exe")
        original = Path.lstat

        # The Windows sandbox forbids creating hard links. Give the replay
        # path the same file identity as the CLI, as a hard link would have.
        def alias_stat(path):
            return original(cli if path == replay else path)

        with patch.object(Path, "lstat", alias_stat):
            with self.assertRaisesRegex(ValueError, "replay"):
                self.bundle()

    def test_links_and_reparse_points_rejected_before_open(self):
        # Simulate Windows reparse flags without privileges or actual redirects.
        original = Path.lstat
        for name, mode, flags in (
            ("README.md", stat.S_IFLNK, 0),
            ("LICENSES/MIT.txt", stat.S_IFREG, stat.FILE_ATTRIBUTE_REPARSE_POINT),
            ("target", stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT),
            ("out", stat.S_IFDIR, stat.FILE_ATTRIBUTE_REPARSE_POINT),
        ):
            def fake_stat(path):
                if path == self.root / name:
                    return SimpleNamespace(st_mode=mode, st_file_attributes=flags)
                return original(path)

            with self.subTest(path=name), patch.object(Path, "lstat", fake_stat):
                with self.assertRaisesRegex(ValueError, "Redirected"):
                    self.bundle(notices="out/notices.txt")

    def test_redirected_git_source_fails_even_if_not_in_payload(self):
        original = Path.lstat

        def fake_stat(path):
            if path == self.root / "src":
                return SimpleNamespace(st_mode=stat.S_IFLNK)
            return original(path)

        replies = [b"fixture", b"dirty", b"src/file.rs\0"]
        with patch.object(package, "git", side_effect=replies), patch.object(Path, "lstat", fake_stat):
            with self.assertRaisesRegex(ValueError, "Redirected"):
                package.checkout()


if __name__ == "__main__":
    unittest.main()
