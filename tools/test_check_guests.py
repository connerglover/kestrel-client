"""Synthetic guest audit fixtures. Run python -B -m unittest tools.test_check_guests."""

from hashlib import sha256
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools import check_guests as audit


# Minimal Wasm headers and distinct custom sections. No guest runs in this suite.
MAGIC = b"\x00asm\x01\x00\x00\x00"
FPS = MAGIC + b"\x00\x04\x03fps"
KEYS = MAGIC + b"\x00\x05\x04keys"


def executable(fps=FPS, keys=KEYS):
    return b"MZ-fixture" + keys + b"-padding-" + fps + b"-end"


class GuestAuditTests(unittest.TestCase):
    def setUp(self):
        out = audit.package_dev.ROOT / "out"
        out.mkdir(exist_ok=True)
        audit.package_dev.local_stat(out, directory=True)
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=out)))
        self.enterContext(patch.object(audit.package_dev, "ROOT", self.root))
        self.enterContext(patch("subprocess.Popen", side_effect=AssertionError("unexpected process")))
        self.build = self.root / "target/debug/build"

    def pair(self, digit="a", fps=FPS, keys=KEYS):
        folder = self.build / ("kestrel-cli-" + digit * 16) / "out"
        folder.mkdir(parents=True)
        for name, data in (("fps.wasm", fps), ("keys.wasm", keys)):
            if data is not None:
                (folder / name).write_bytes(data)
        return folder

    def test_matching_bytes_and_identical_builds_have_one_digest_per_role(self):
        expected = {"fps.wasm": sha256(FPS).hexdigest(), "keys.wasm": sha256(KEYS).hexdigest()}
        self.pair()
        self.assertEqual(audit.check_artifacts(executable()), expected)
        self.pair("b")
        self.pair("c", fps=None, keys=None)
        (self.build / ("kestrel-cli-" + "d" * 16)).mkdir()
        self.assertEqual(audit.check_artifacts(executable()), expected)

    def test_equal_size_stale_guest_cannot_match_embedded_bytes(self):
        folder = self.pair()
        for name, original in (("fps.wasm", FPS), ("keys.wasm", KEYS)):
            with self.subTest(name=name):
                path = folder / name
                path.write_bytes(original[:-1] + b"x")
                with self.assertRaises(ValueError):
                    audit.check_artifacts(executable())
                path.write_bytes(original)

    def test_ambiguous_builds_fail_even_when_one_pair_matches(self):
        self.pair()
        self.pair("b", keys=KEYS[:-1] + b"x")
        for keys in (KEYS, KEYS[:-1] + b"x"):
            with self.subTest(keys=keys), self.assertRaises(ValueError):
                audit.check_artifacts(executable(keys=keys))

    def test_missing_and_split_guests_cannot_be_combined_across_builds(self):
        self.pair(keys=None)
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable())
        self.pair("b", fps=None)
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable())
        self.pair("c")
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable())

    def test_no_guest_build(self):
        self.pair(fps=None, keys=None)
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable())

    def test_missing_duplicate_and_extra_embedded_modules(self):
        self.pair()
        for case, exe in {
            "missing fps": executable(fps=b""),
            "missing keys": executable(keys=b""),
            "duplicate fps": executable() + FPS,
            "duplicate keys": executable() + KEYS,
            "two copies of one guest": executable(keys=FPS),
            "third module": executable() + MAGIC + b"\x00\x01\x00",
        }.items():
            with self.subTest(case=case), self.assertRaises(ValueError):
                audit.check_artifacts(exe)

    def test_invalid_or_indistinguishable_artifacts(self):
        folder = self.pair()
        for candidate in (b"", MAGIC, b"fake" + FPS[4:], KEYS):
            with self.subTest(candidate=candidate):
                (folder / "fps.wasm").write_bytes(candidate)
                with self.assertRaises(ValueError):
                    audit.check_artifacts(executable(fps=candidate))

    def test_module_size_boundary(self):
        limit = 2 * 1024 * 1024
        at_limit = FPS.ljust(limit, b"\0")
        folder = self.pair(fps=at_limit)
        self.assertEqual(audit.check_artifacts(executable(fps=at_limit))["fps.wasm"],
                         sha256(at_limit).hexdigest())
        (folder / "fps.wasm").write_bytes(at_limit + b"\0")
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable(fps=at_limit + b"\0"))

    def test_rejects_hard_link_even_when_bytes_match(self):
        guest = self.pair() / "keys.wasm"
        try:
            (self.root / "second-name").hardlink_to(guest)
        except OSError as error:
            self.skipTest(f"Hard-link fixture unavailable (errno {error.errno})")
        with self.assertRaises(ValueError):
            audit.check_artifacts(executable())

    def test_rejects_change_during_read_even_when_bytes_match(self):
        guest = self.pair() / "fps.wasm"
        original = audit.package_dev.local_stat
        observed = 0

        def stat(path, **kwargs):
            nonlocal observed
            if path == guest:
                observed += 1
                if observed == 2:
                    before = path.stat()
                    os.utime(path, ns=(before.st_atime_ns, before.st_mtime_ns + 10_000_000_000))
            return original(path, **kwargs)

        with patch.object(audit.package_dev, "local_stat", side_effect=stat):
            with self.assertRaises(ValueError):
                audit.check_artifacts(executable())
        self.assertEqual(observed, 2)

    def graph(self):
        sdk = self.root / "crates/sdk"
        edge = dict(name="kestrel-sdk", kind=None, path=str(sdk), source=None,
                    target=None, optional=False)
        packages = [dict(name="kestrel-sdk", manifest_path=str(sdk / "Cargo.toml"),
                         source=None, dependencies=[], targets=[{"kind": ["lib"]}])]
        for role in ("fps", "keys"):
            packages.append(dict(
                name="kestrel-" + role, source=None, dependencies=[edge.copy()],
                manifest_path=str(self.root / "plugins" / role / "Cargo.toml"),
                targets=[{"kind": ["cdylib", "rlib"]}],
            ))
        return {"packages": packages}

    def test_only_local_sdk_is_needed_for_normal_builds(self):
        graph = self.graph()
        self.assertIsNone(audit.check_graph(graph))
        graph["packages"][1]["dependencies"].append(
            dict(name="test-only", kind="dev", source="registry+fixture", target=None, optional=False)
        )
        self.assertIsNone(audit.check_graph(graph))

    def test_each_guest_and_sdk_must_have_one_local_identity(self):
        for index in range(3):
            for change in ("missing", "duplicate", "source", "manifest"):
                with self.subTest(index=index, change=change):
                    graph = self.graph()
                    packages = graph["packages"]
                    if change == "missing":
                        packages.pop(index)
                    elif change == "duplicate":
                        packages.append(packages[index].copy())
                    elif change == "source":
                        packages[index]["source"] = "registry+fixture"
                    else:
                        packages[index]["manifest_path"] = str(self.root / "another/Cargo.toml")
                    with self.assertRaises(ValueError):
                        audit.check_graph(graph)

    def test_replacing_or_weakening_sdk_dependency_fails(self):
        for index in (1, 2):
            for change in (
                {"name": "other"}, {"path": str(self.root / "another")}, {"path": None},
                {"source": "registry+fixture"}, {"optional": True}, {"target": "cfg(windows)"},
                {"kind": "build"}, {"kind": "dev"},
            ):
                with self.subTest(index=index, change=change):
                    graph = self.graph()
                    graph["packages"][index]["dependencies"][0].update(change)
                    with self.assertRaises(ValueError):
                        audit.check_graph(graph)

    def test_additional_dependencies_and_build_hooks_fail(self):
        for index in range(3):
            for change in ("normal", "build", "custom-build", "proc-macro"):
                with self.subTest(index=index, change=change):
                    graph = self.graph()
                    package = graph["packages"][index]
                    if change in ("normal", "build"):
                        package["dependencies"].append(dict(
                            name="unexpected", source="registry+fixture", optional=False,
                            kind=None if change == "normal" else change, target=None,
                        ))
                    else:
                        package["targets"].append({"kind": [change]})
                    with self.assertRaises(ValueError):
                        audit.check_graph(graph)
