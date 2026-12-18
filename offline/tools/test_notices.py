"""Synthetic offline notice checks. Run python -B -m unittest tools.test_notices."""

from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from tools import notice_sources, notices, verify_dev


class SourceHeaderTests(unittest.TestCase):
    def setUp(self):
        output = notices.ROOT / "out"
        output.mkdir(exist_ok=True)
        self.assertFalse(output.is_symlink() or output.is_junction())
        root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=output)))
        self.path = root / "src/lib.rs"
        self.path.parent.mkdir()
        self.excerpt = b"/* fixture attribution */"
        self.path.write_bytes(self.excerpt + b"\nprivate fixture body")
        self.enterContext(patch.object(notices, "PARSER_HEADER_BYTES", len(self.excerpt)))
        self.enterContext(patch.dict(notices.PARSER_HEADERS, {
            "src/lib.rs": sha256(self.excerpt).hexdigest(),
        }, clear=True))
        pkg = dict(name="wasmparser", version="0.228.0", source="registry+fixture",
                   manifest_path=str(root / "Cargo.toml"), license_file=None,
                   license="MIT OR Apache-2.0")
        self.enterContext(patch.object(notices, "packages", return_value=[pkg]))
        self.lock = (f'[[package]]\nname="wasmparser"\nversion="0.228.0"\n'
                     f'source="registry+fixture"\nchecksum="{notices.PARSER_ARCHIVE}"\n').encode()

    def render(self):
        report, issues = notices.render({}, self.lock, "kestrel-cli")
        self.assertEqual(len(issues), 1)
        for reason in ("no notice files", "MIT text not identified", "Apache-2.0 text not identified"):
            self.assertIn(reason, issues[0])
        return report.encode()

    def verify(self, report):
        return verify_dev.check_notices(BytesIO(report), sha256(self.lock).hexdigest())

    def test_pinned_header_only_and_review_still_required(self):
        report = self.render()
        self.assertIn(self.excerpt, report)
        self.assertNotIn(b"private fixture body", report)
        self.assertEqual(self.verify(report), (1, 1))
        for before, after in (
            (self.excerpt, b"altered"),
            (b"src/lib.rs", b"src/else.rs"),
            (b" Includes pinned wasmparser source headers.", b""),
            (b"no notice files, ", b""),
            (b"source headers included for attribution only", b"other"),
        ):
            with self.subTest(before=before), self.assertRaises(ValueError):
                self.verify(report.replace(before, after))

    def test_unreviewed_archive_does_not_inherit_attribution(self):
        self.lock = self.lock.replace(notices.PARSER_ARCHIVE.encode(), b"f" * 64)
        self.path.unlink()
        report = self.render()
        self.assertNotIn(b"source header", report)
        self.assertNotIn(b"Upstream license: ", report)
        self.assertIn(b"upstream license still missing", report)
        self.assertEqual(self.verify(report), (1, 1))

    def test_missing_or_changed_cached_header_fails(self):
        self.path.write_bytes(b"unreviewed header")
        with self.assertRaises(ValueError):
            self.render()
        self.path.unlink()
        with self.assertRaises(FileNotFoundError):
            self.render()

    def test_all_pinned_packages_retain_individual_attribution_and_review_flags(self):
        lock = (notices.ROOT / "Cargo.lock").read_bytes()
        locked = {(p["name"], p["version"], p.get("checksum")): p
                  for p in tomllib.loads(lock.decode())["package"]}
        pins = notice_sources.PINNED
        self.assertEqual({key[0] for key in pins}, {
            "profiling", "spirv", "wasmi", "wasmi_collections", "wasmi_core", "wasmi_ir", "wasmparser",
        })
        # No standalone documents in the fixture. The local pin may supplement
        # a package's attribution but must not silently clear any review.
        packages = [
            dict(locked[key], license="MIT OR Apache-2.0", license_file=None,
                 manifest_path=str(self.path.parents[1] / "Cargo.toml"))
            for key in pins
        ]
        with patch.object(notices, "packages", return_value=packages):
            report, issues = notices.render({}, lock, "kestrel-cli")
        self.assertEqual(verify_dev.check_notices(BytesIO(report.encode()), sha256(lock).hexdigest()),
                         (len(pins), len(pins)))
        self.assertEqual(report.count(self.excerpt.decode()), 1)
        self.assertNotIn("private fixture body", report)
        _, *sections = report.split("\n" + "=" * 72 + "\n")
        reviews = dict(line.split(" — ", 1) for line in issues)
        for (name, version, checksum), pin in pins.items():
            title = f"{name} {version}"
            with self.subTest(package=title):
                section, = (s for s in sections if s.startswith(title + "\n"))
                self.assertIn("Cargo.lock checksum: " + checksum, section)
                self.assertEqual(section.count("Upstream license: "), 1)
                text = (notices.ROOT / "LICENSES/third-party" / pin.filename).read_bytes()
                self.assertEqual(sha256(text).hexdigest(), pin.sha256)
                self.assertRegex(pin.url, r"^https://raw\.githubusercontent\.com/[^/]+/[^/]+/[0-9a-f]{40}/")
                self.assertIn(f"--- Upstream license: {pin.url} SHA-256 {pin.sha256} ---\n"
                              + text.decode(), section)
                self.assertTrue({
                    "no notice files", "MIT text not identified", "Apache-2.0 text not identified",
                    "check copyright attribution", "pinned upstream license included for review",
                } <= set(reviews[title].split(", ")))

    def test_supplement_requires_matching_name_version_and_archive(self):
        for name, version, checksum in notice_sources.PINNED:
            for identity in ((name + "_other", version, checksum), (name, "0.0.0", checksum),
                             (name, version, "0" * 64)):
                with self.subTest(identity=identity):
                    self.assertEqual(notice_sources.pinned_documents(*identity), {})

    def test_missing_or_altered_supplement_fails_generation_without_fallback(self):
        key = ("wasmparser", "0.228.0", notices.PARSER_ARCHIVE)
        filename = notice_sources.PINNED[key].filename
        root = self.path.parents[1] / "supplement-fixture"
        path = root / "LICENSES/third-party" / filename
        path.parent.mkdir(parents=True)
        original = (notice_sources.ROOT / "LICENSES/third-party" / filename).read_bytes()
        # Keep the fake supplement root separate from the cached crate root.
        with patch.object(notice_sources, "ROOT", root):
            with self.assertRaises(FileNotFoundError):
                self.render()
            path.write_bytes(b"X" + original[1:])
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                self.render()
            path.write_bytes(original)
            report = self.render()
            self.assertIn(original, report)
            self.assertEqual(self.verify(report), (1, 1))


class NoticeScopeTests(unittest.TestCase):
    # The full metadata graph contains optional features and replay-only packages.
    edges = {
        "kestrel-cli": ["kestrel-core", "kestrel-worker-limits", "windows", "dev-only"],
        "kestrel-worker-limits": ["windows"],
        "kestrel-core": ["derive", "shared", "feature-only"],
        "derive": ["build-helper"],
        "build-helper": ["shared"],
        "kestrel-game": ["png", "shared-older"],
        "png": ["shared"],
    }
    tree = b"""kestrel-cli v1.0.0 (C:\\workspace with spaces\\cli)
kestrel-core v1.0.0 (C:\\workspace with spaces\\core)
derive v1.0.0 (proc-macro)
build-helper v1.0.0
shared v1.0.0
shared v1.0.0 (*)
kestrel-worker-limits v1.0.0 (C:\\workspace with spaces\\crates\\worker-limits)
windows v0.62.2
windows v0.62.2 (*)
"""

    def setUp(self):
        output = notices.ROOT / "out"
        output.mkdir(exist_ok=True)
        self.assertFalse(output.is_symlink() or output.is_junction())
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=output))).resolve()
        self.report = self.root / "out" / "notices.txt"
        self.enterContext(patch.object(notices, "ROOT", self.root))
        self.enterContext(patch.object(notices, "OUTPUT", self.report))
        self.cargo = self.enterContext(patch.object(notices.subprocess, "check_output"))

        keys = sorted(set(self.edges).union(*self.edges.values()))
        members = [key for key in keys if key.startswith("kestrel-")]
        packages, lock = [], []
        for key in keys:
            name = key.removesuffix("-older")
            version = {"shared-older": "0.9.0", "windows": "0.62.2"}.get(key, "1.0.0")
            folder = self.root / key
            folder.mkdir()
            source = None if key in members else "registry+https://registry.invalid"
            packages.append(dict(id=key, name=name, version=version, source=source,
                                 manifest_path=str(folder / "Cargo.toml"),
                                 license="MIT", license_file=None))
            if source:
                lock.append(f'[[package]]\nname="{name}"\nversion="{version}"\n'
                            f'source="{source}"\nchecksum="{key}"\n')
                (folder / "LICENSE").write_text(
                    f"Copyright 2026 Fixture\nPermission is hereby granted\nDocument for {key}\n"
                )
        self.metadata = {
            "workspace_root": str(self.root),
            "workspace_members": members,
            "packages": packages,
            "resolve": {"nodes": [{"id": k, "dependencies": self.edges.get(k, [])} for k in keys]},
        }
        self.lock = self.root / "Cargo.lock"
        self.lock.write_text("".join(lock))

    def invoke(self, *args):
        self.cargo.side_effect = [json.dumps(self.metadata).encode(), self.tree]
        with patch("sys.argv", ["notices.py", *args]), patch("builtins.print"):
            return notices.main()

    def test_scoped_cli_includes_build_and_windows_but_excludes_other_features(self):
        before = self.lock.read_bytes()
        self.assertEqual(self.invoke("--package", "kestrel-cli"), 0)
        metadata, tree = [call.args[0] for call in self.cargo.call_args_list]
        for cmd in (metadata, tree):
            self.assertIn("--locked", cmd)
            self.assertIn("--offline", cmd)
        target = "x86_64-pc-windows-msvc"
        self.assertEqual(metadata[metadata.index("--filter-platform") + 1], target)
        self.assertEqual(tree[tree.index("--target") + 1], target)
        self.assertEqual(tree[tree.index("--edges") + 1], "normal,build")
        self.assertEqual(tree[tree.index("--package") + 1], "kestrel-cli")
        text = self.report.read_text(encoding="utf-8")
        self.assertIn("External packages: 4", text)
        self.assertNotIn("kestrel-worker-limits", text)
        self.assertEqual(text.count("\nwindows 0.62.2\n"), 1)
        documents = [line for line in text.splitlines() if line.startswith("Document for ")]
        self.assertEqual(documents, ["Document for " + key for key in
                                     ("build-helper", "derive", "shared", "windows")])
        self.assertEqual(self.lock.read_bytes(), before)

    def test_unscoped_includes_all_reachable_versions_without_tree(self):
        self.assertEqual(self.invoke(), 0)
        self.cargo.assert_called_once()
        text = self.report.read_text(encoding="utf-8")
        self.assertIn("External packages: 8", text)
        for item in ("dev-only", "feature-only", "png", "shared-older"):
            self.assertIn(f"Document for {item}\n", text)
        self.assertNotIn("kestrel-game", text)

    def test_non_member_is_rejected_before_tree(self):
        with self.assertRaisesRegex(ValueError, "workspace member"):
            self.invoke("--package", "png")
        self.cargo.assert_called_once()
        self.assertFalse(self.report.exists())

    def test_tree_mismatch_preserves_previous_report(self):
        self.report.parent.mkdir()
        self.report.write_bytes(b"prior")
        for tree in (b"", b"shared v1.0.0\n", self.tree + b"unknown v1.0.0\n",
                     self.tree + b"windows v9.9.9\n"):
            with self.subTest(tree=tree), self.assertRaises(ValueError):
                self.tree = tree
                self.invoke("--package", "kestrel-cli")
            self.assertEqual(self.report.read_bytes(), b"prior")

    def test_same_name_and_version_from_another_source_is_ambiguous(self):
        shared = next(p for p in self.metadata["packages"] if p["id"] == "shared")
        self.metadata["packages"].append(dict(shared, id="alternate", source="registry+other"))
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            self.invoke("--package", "kestrel-cli")
        self.assertFalse(self.report.exists())

    def test_only_selected_missing_text_requires_review(self):
        (self.root / "png" / "LICENSE").unlink()
        self.assertEqual(self.invoke("--package", "kestrel-cli"), 0)
        (self.root / "build-helper" / "LICENSE").unlink()
        self.assertEqual(self.invoke("--package", "kestrel-cli"), 1)
        text = self.report.read_text(encoding="utf-8")
        self.assertIn("Packages requiring review: 1", text)
        self.assertIn("build-helper 1.0.0 — no notice files", text)


if __name__ == "__main__":
    unittest.main()
