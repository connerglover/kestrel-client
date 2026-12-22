"""Synthetic ZIP checks. Run python -B -m unittest tools.test_verify_dev."""

from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import warnings
from zipfile import BadZipFile, ZIP_DEFLATED, ZipFile

from tools import notice_sources, package_dev, verify_dev


def notice_report(lock, flagged=1):
    names = ("first", "second")
    reviews = "".join(f"{name} 1.0.0 — check terms manually\n" for name in names[:flagged])
    sections = "".join(
        f"\n{'=' * 72}\n{name} 1.0.0\nDeclared license: MIT\n"
        f"Cargo.lock checksum: {'a' * 64}\n\n--- LICENSE ---\nFixture text\n"
        for name in names
    )
    return (
        "Kestrel third-party notices\n"
        "Target: x86_64-pc-windows-msvc (kestrel-cli, default features, normal and build dependencies)\n"
        f"Cargo.lock SHA-256: {sha256(lock).hexdigest()}\n"
        "External packages: 2\n"
        "Scope: crate root notices, notice directories and declared license files.\n"
        "Review vendored material, assets, native components and the final distribution separately.\n"
        f"Packages requiring review: {flagged}\n{reviews}{sections}"
    ).encode()


class VerifyTests(unittest.TestCase):
    def fixture(self, notices=False, edit=None, transform=None, report=None):
        items = package_dev.payload("debug", package_dev.NOTICES if notices else None)
        payloads = {name: b"fixture-" + name.encode() for name in sorted(items)}
        if notices:
            payloads["NOTICES.txt"] = notice_report(payloads["Cargo.lock"]) if report is None else report
        doc = {
            "format": 1, "profile": "debug", "purpose": verify_dev.PURPOSE,
            "checkout_at_packaging": {"dirty": False, "revision": "c" * 40, "source_sha256": "a" * 64},
            "external_notices_included": notices,
            "files": {name: {"sha256": sha256(data).hexdigest(), "bytes": len(data)}
                      for name, data in payloads.items()},
        }
        if edit:
            edit(doc)
        payloads["manifest.json"] = json.dumps(doc).encode()
        stream = BytesIO()
        with ZipFile(stream, "w") as archive, warnings.catch_warnings():
            warnings.simplefilter("ignore", UserWarning)
            for name, data in payloads.items():
                info = package_dev.entry(name)
                if transform and name == "README.md":
                    info, data = transform(info, data)
                archive.writestr(info, data)
        return stream.getvalue()

    def reject(self, raw):
        with self.assertRaises((ValueError, BadZipFile)):
            verify_dev.verify_stream(BytesIO(raw))

    def test_required_and_optional_payloads(self):
        for notices in (False, True):
            data = self.fixture(notices)
            manifest, digest = verify_dev.verify_stream(BytesIO(data))
            self.assertEqual(digest, sha256(data).hexdigest())
            self.assertEqual(len(manifest["files"]), 8 + int(notices))

    def test_stale_notice_hash_even_when_manifest_is_consistent(self):
        raw = self.fixture(True, report=notice_report(b"another lock"))
        with self.assertRaisesRegex(ValueError, "archived Cargo.lock"):
            verify_dev.verify_stream(BytesIO(raw))

    def test_strict_cli_scope_and_counts(self):
        valid = notice_report(b"fixture-Cargo.lock")
        for old, new in (
            (b"kestrel-cli", b"kestrel-game"),
            (b"x86_64-pc-windows-msvc", b"aarch64-pc-windows-msvc"),
            (b"kestrel-cli, default features, normal and build dependencies",
             b"default workspace features, including build and dev dependencies"),
            (b"External packages: 2", b"External packages: 02"),
            (b"review: 1", b"review: 3"),
            (b"review: 1", b"review: -1"),
            (b"review: 1", b"review: " + b"1" * 513),
            (b"\n", b"\r\n"),
        ):
            with self.subTest(field=old, replacement=new):
                self.reject(self.fixture(True, report=valid.replace(old, new)))
        self.reject(self.fixture(True, report=valid.split(b"Packages requiring")[0]))
        self.reject(self.fixture(True, report=b"Untrusted preface\n" + valid))

    def test_review_count_endpoints(self):
        for count in (0, 2):
            report = notice_report(b"fixture-Cargo.lock", count)
            verify_dev.verify_stream(BytesIO(self.fixture(True, report=report)))

    def test_invalid_notices_with_matching_manifest(self):
        valid = notice_report(b"fixture-Cargo.lock")
        for report in (
            valid.split(b"first")[0], valid + b"\x00\n", valid + b"\xff\n",
            valid.replace(b"review: 1", b"review: 0"),
            valid.replace(b"packages: 2", b"packages: 1"),
            valid.replace(b"second 1.0.0", b"first 1.0.0"),
            valid.replace(b"first", b"unknown", 1),
            valid.replace(b"Fixture text", b""),
            valid + b"\n--- LICENSE-EMPTY ---\n",
            valid.replace(b"Cargo.lock checksum:", b"Checksum:"),
            valid.replace(b"\n--- LICENSE ---\nFixture text\n", b""),
        ):
            self.reject(self.fixture(True, report=report))

    def test_explicit_review_allows_missing_document(self):
        report = notice_report(b"fixture-Cargo.lock")
        report = report.replace(b"check terms manually", b"no notice files")
        report = report.replace(b"\n--- LICENSE ---\nFixture text\n", b"", 1)
        verify_dev.verify_stream(BytesIO(self.fixture(True, report=report)))

    def test_legacy_source_header_report_without_supplement_still_verifies(self):
        # Construct the old format directly, independent of the current collector.
        header = b"/* Historical fixture attribution */"
        report = notice_report(b"fixture-Cargo.lock")
        report = report.replace(b"first 1.0.0", b"wasmparser 0.228.0")
        report = report.replace(b"declared license files.",
                                b"declared license files. Includes pinned wasmparser source headers.")
        report = report.replace(b"check terms manually",
                                b"no notice files, source headers included for attribution only")
        report = report.replace(b"a" * 64, verify_dev.PARSER_ARCHIVE.encode(), 1)
        report = report.replace(b"--- LICENSE ---\nFixture text",
                                b"--- src/lib.rs (source header only) ---\n" + header, 1)
        with patch.dict(verify_dev.PARSER_HEADERS, {"src/lib.rs": sha256(header).hexdigest()}, clear=True):
            verify_dev.verify_stream(BytesIO(self.fixture(True, report=report)))
            self.reject(self.fixture(True, report=report.replace(header, b"/* Changed */")))

    def test_supplement_binding_survives_manifest_rehash(self):
        key, = (key for key in notice_sources.PINNED if key[0] == "profiling")
        name, version, archive = key
        pin = notice_sources.PINNED[key]
        text = notice_sources.pinned_documents(*key)[pin.label].encode()
        title = f"{name} {version}".encode()
        scope = b" Includes pinned upstream license texts. Review flags assess packaged documents first."
        reason = b"pinned upstream license included for review"
        review = (b"no notice files, MIT text not identified, check copyright attribution, " + reason)
        document = b"--- " + pin.label.encode() + b" ---\n" + text
        report = notice_report(b"fixture-Cargo.lock")
        report = report.replace(b"first 1.0.0", title)
        report = report.replace(b"declared license files.", b"declared license files." + scope)
        report = report.replace(b"check terms manually", review)
        report = report.replace(b"a" * 64, archive.encode(), 1)
        report = report.replace(b"--- LICENSE ---\nFixture text", document, 1)
        verify_dev.verify_stream(BytesIO(self.fixture(True, report=report)))

        # Rebuild the ZIP, including its hashes, for each change. The notices
        # verifier must reject mismatches independently of ZIP consistency.
        for before, after in (
            (title, b"profiling 0.0.0"),
            (title, b"unrelated 1.0.18"),
            (archive.encode(), b"9" * 64),
            (pin.url.encode(), b"https://example.invalid/LICENSE"),
            (pin.sha256.encode(), b"1" * 64),
            (text, text + b" changed"),
            (document, document + b"\n\n" + document),
            (document, b"--- LICENSE ---\nUnverified replacement"),
            (scope, b""),
            (b"no notice files, ", b""),
            (reason, b"check terms manually"),
        ):
            with self.subTest(field=before[:60]):
                changed = report.replace(before, after)
                self.assertNotEqual(changed, report)
                self.reject(self.fixture(True, report=changed))

    def test_filename_and_expected_digest(self):
        raw = self.fixture()
        expected = sha256(raw).hexdigest()
        output = package_dev.ROOT / "out"
        output.mkdir(exist_ok=True)
        package_dev.local_stat(output, directory=True)
        with tempfile.TemporaryDirectory(dir=output) as temp:
            path = Path(temp) / f"kestrel-local-windows-debug-{expected[:16]}.zip"
            path.write_bytes(raw)
            self.assertEqual(verify_dev.verify(path, expected)[1], expected)
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                verify_dev.verify(path, "0" * 64)
            other = path.with_name(path.name.replace("debug", "release"))
            other.write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "name"):
                verify_dev.verify(other)
            upper = other.with_name(other.name.upper().replace("RELEASE", "WRONG"))
            upper.write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "name"):
                verify_dev.verify(upper)

    def test_duplicate_alias_and_unsupported_names(self):
        for name in ("LICENSE", "readme.MD", "README.md.", "README.md:alt", "../README.md",
                     "/README.md", "C:/README.md", "kestrel-replay.exe", "README.md/"):
            with self.subTest(name=name):
                self.reject(self.fixture(transform=lambda _, data: (package_dev.entry(name), data)))
        raw = self.fixture()
        self.reject(raw.replace(b"README.md", b"READ\x00E.md"))
        self.reject(raw.replace(b"LICENSES/", b"LICENSES\\"))
        self.reject(raw.replace(b"README.md", b"OTHER.txt", 1))

    def test_symlink_compression_and_extra_fields(self):
        for key, value in (("external_attr", (stat.S_IFLNK | 0o777) << 16),
                           ("compress_type", ZIP_DEFLATED), ("extra", b"\xab\xcd\x00\x00")):
            def alter(info, data):
                setattr(info, key, value)
                return info, data

            with self.subTest(key=key):
                self.reject(self.fixture(transform=alter))

    def test_size_limits(self):
        raw = self.fixture()
        with patch.object(verify_dev, "MAX_ARCHIVE", len(raw) - 1):
            self.reject(raw)
        with patch.dict(verify_dev.LIMITS, {"README.md": 4}):
            self.reject(raw)

    def test_hashes_schema_and_notices(self):
        for edit in (
            lambda doc: doc["files"]["README.md"].update(sha256="0" * 64),
            lambda doc: doc["files"]["README.md"].update(bytes=1),
            lambda doc: doc["files"].pop("kestrel.exe"),
            lambda doc: doc.update(format=True),
            lambda doc: doc.update(external_notices_included=True),
            lambda doc: doc["checkout_at_packaging"].update(revision="unknown"),
        ):
            self.reject(self.fixture(edit=edit))
        with self.assertRaisesRegex(ValueError, "Duplicate JSON"):
            verify_dev.check_manifest(b'{"format":1,"format":1}', set())

    def test_truncation_hidden_bytes_and_corruption(self):
        raw = self.fixture()
        for bad in (raw[:-5], b"hidden" + raw, raw + b"hidden",
                    raw.replace(b"fixture-kestrel.exe", b"changed-kestrel.exe")):
            self.reject(bad)
