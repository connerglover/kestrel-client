"""Synthetic inputs exercise the offline local-session comparison only."""
from contextlib import redirect_stdout
from copy import deepcopy
from hashlib import sha256
from io import StringIO
import gzip
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from unittest.mock import patch

from local_session import ROLES, main
from test_frame_evidence import png
from test_server_motion import player


def fixture():
    manifest = {
        "schema": 1, "target": "1.8.9", "evidence": "fixture",
        "fixture_sha256": "1" * 64, "input_sha256": "2" * 64,
        "server_build_sha256": "3" * 64,
        "builds": {"vanilla": "4" * 64, "kestrel": "5" * 64},
        "observers": {"vanilla": "6" * 64, "kestrel": "7" * 64},
        "forward_axis": "z", "forward_sign": -1, "update_block": [1, 65, -4],
        "marker": "8" * 64,
        "before": {"block": "9" * 64, "entity_present": True, "entity_visible": True},
        "after": {"block": "a" * 64, "entity_present": True, "entity_visible": False},
        "resource": "b" * 64, "fallback": "c" * 64,
    }
    captures = []
    for seq, role in enumerate(ROLES, start=1):
        capture = {
            "schema": 1, "role": role, "sequence": seq,
            "build_sha256": manifest["builds"][role],
            "observer_sha256": manifest["observers"][role],
            **{key: manifest[key] for key in ("server_build_sha256", "fixture_sha256",
                                             "input_sha256")},
            "spawn": {"accepted": True, "dimension": 0, "mode": 0, "feet": [0, 65, 0],
                      "facing": [179.5 if role == "vanilla" else -179.5, 0]},
            "movement": {"held_ticks": 12, "settled": True, "saved_feet": [0, 65, -3],
                         "corrected_to_start": False, "flushed": True},
            "resource": {"marker": manifest["resource"], "fallback": manifest["fallback"]},
            "reconnect": {"server_leave": True, "fresh_login": True, "dimension": 0,
                          "marker": manifest["marker"], "feet": [0, 65, -3],
                          "stale_entities": False, "stale_bindings": False,
                          "stale_frames": False},
        }
        for revision, stage in enumerate(("before", "after"), start=1):
            capture[stage] = {
                **manifest[stage], "marker": manifest["marker"], "frame_sha256": format(2 * seq + revision, "x") * 64,
                "update_block": manifest["update_block"],
            }
            if role == "kestrel":
                capture[stage].update(section_revision=revision, entity_revision=1)
        captures.append(capture)
    return manifest, captures


class LocalSessionTest(unittest.TestCase):
    def run_case(self, manifest, captures, *, trailer=b"", saves=(), frames=()):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            manifest_path = root / "manifest.json"
            raw = json.dumps(manifest).encode()
            manifest_path.write_bytes(raw)
            paths = [str(manifest_path)]
            for index, capture in enumerate(captures):
                path = root / f"{index}.json"
                capture = {**capture, "manifest_sha256": sha256(raw).hexdigest()}
                path.write_bytes(json.dumps(capture).encode() + (trailer if index == 0 else b""))
                paths.append(str(path))
            output = StringIO()
            with redirect_stdout(output):
                if saves:
                    paths.extend(["--saves", *saves])
                if frames:
                    paths.extend(["--frames", *frames])
                code = main(paths)
            return code, output.getvalue()

    def test_wrap_boundary_and_reversed_order(self):
        manifest, captures = fixture()
        captures[1]["movement"]["saved_feet"][2] += 1 / 32
        code, report = self.run_case(manifest, captures)
        self.assertEqual(code, 0, report)
        self.assertIn("Matched fixture records", report)
        self.assertIn("record-only", report)

    def test_matching_bad_runs_still_diverge(self):
        for yaw, y, z, reason in (
            (180, 65, -0.01, "movement.saved_feet[2]"),
            (180, 65, -1 / 32, "movement.saved_feet[2]"),
            (0, 65, -3, "spawn.facing"),
            (180, 120, -3, "movement.saved_feet[1]"),
        ):
            with self.subTest(yaw=yaw, y=y, z=z):
                manifest, captures = fixture()
                for capture in captures:
                    capture["spawn"]["facing"] = [yaw, 0]
                    capture["movement"]["saved_feet"] = [0, y, z]
                    capture["reconnect"]["feet"] = [0, y, z]
                code, report = self.run_case(manifest, captures)
                self.assertEqual(code, 1, report)
                self.assertIn(reason, report)

    def test_all_cardinal_lanes(self):
        for axis, sign, yaw in (("x", 1, -90), ("x", -1, 90), ("z", 1, 0), ("z", -1, 180)):
            manifest, captures = fixture()
            manifest.update(forward_axis=axis, forward_sign=sign)
            end = [sign * 3, 65, 0] if axis == "x" else [0, 65, sign * 3]
            for capture in captures:
                capture["spawn"]["facing"] = [yaw, 0]
                capture["movement"]["saved_feet"] = capture["reconnect"]["feet"] = end
            self.assertEqual(self.run_case(manifest, captures)[0], 0)

    def frame_files(self, folder, captures):
        names = [f"private{i}.png" for i in range(8)]
        for index, name in enumerate(names):
            data = png(index)
            (folder / name).write_bytes(data)
            stage = ("before", "after")[index % 2]
            captures[index // 2][stage]["frame_sha256"] = sha256(data).hexdigest()
        return names

    def test_frames_bind_each_stage_and_reject_matching_invalid_png(self):
        manifest, captures = fixture()
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("server_motion.ROOT", root))
        folder = root / "out" / "local-189"
        folder.mkdir(parents=True)
        names = self.frame_files(folder, captures)
        code, report = self.run_case(manifest, captures, frames=names)
        self.assertEqual(code, 0, report)
        self.assertIn("no server saves checked", report)
        self.assertIn("visual equivalence unverified", report)
        for index in range(8):
            bad = deepcopy(captures)
            stage = ("before", "after")[index % 2]
            bad[index // 2][stage]["frame_sha256"] = "f" * 64
            code, report = self.run_case(manifest, bad, frames=names)
            self.assertEqual(code, 2, report)
            self.assertIn(f"capture {index // 2 + 1} {stage}", report)
            self.assertNotIn("private", report)
        for wrong in (names[::-1], names[:2] * 4, names[:7] + ["missing.png"]):
            code, report = self.run_case(manifest, captures, frames=wrong)
            self.assertEqual(code, 2, report)
            self.assertNotIn("missing.png", report)
        malformed = png(rows=b"")
        (folder / names[-1]).write_bytes(malformed)
        captures[-1]["after"]["frame_sha256"] = sha256(malformed).hexdigest()
        self.assertEqual(self.run_case(manifest, captures, frames=names)[0], 2)

    def test_direct_saves_bind_every_capture_and_hide_private_paths(self):
        manifest, captures = fixture()
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("server_motion.ROOT", root))
        folder = root / "out" / "local-189"
        folder.mkdir(parents=True)
        names = [f"private{i}.dat" for i in range(8)]
        for index, name in enumerate(names):
            capture = captures[index // 2]
            end = [0, 65, -3 + (index // 2) / 128]
            capture["movement"]["saved_feet"] = capture["reconnect"]["feet"] = end
            raw = player(end if index % 2 else (0, 65, 0), angle=(180, 0))
            (folder / name).write_bytes(gzip.compress(raw))
        code, report = self.run_case(manifest, captures, saves=names)
        self.assertEqual(code, 0, report)
        self.assertIn("direct save positions checked", report)
        self.assertIn("no retained frames checked", report)
        frames = self.frame_files(folder, captures)
        code, report = self.run_case(manifest, captures, saves=names, frames=frames)
        self.assertEqual(code, 0, report)
        self.assertIn("direct save positions checked", report)
        self.assertIn("retained PNG bytes checked", report)
        # An internally consistent pair from another player cannot replace a
        # single run, even with identical spawn and endpoint coordinates.
        first, last = folder / names[0], folder / names[1]
        original = first.read_bytes(), last.read_bytes()
        first.write_bytes(gzip.compress(player((0, 65, 0), angle=(180, 0), uid=98765)))
        last.write_bytes(gzip.compress(player((0, 65, -3), angle=(180, 0), uid=98765)))
        self.assertEqual(self.run_case(manifest, captures, saves=names)[0], 2)
        first.write_bytes(original[0])
        last.write_bytes(original[1])
        self.assertEqual(self.run_case(manifest, captures, saves=names[:2] * 4)[0], 2)
        swapped = names[2:4] + names[:2] + names[4:]
        self.assertEqual(self.run_case(manifest, captures, saves=swapped)[0], 2)
        for bad in (gzip.compress(player((0, 65, -3.01), angle=(180, 0))), b"bad"):
            (folder / names[-1]).write_bytes(bad)
            code, report = self.run_case(manifest, captures, saves=names)
            self.assertEqual(code, 2, report)
            self.assertIn("capture 4", report)
            self.assertNotIn("private", report)

    def test_semantic_divergences(self):
        for field, key, changed in (
            ("spawn", "accepted", False),
            ("spawn", "dimension", -1),
            ("spawn", "facing", [175, 0]),
            ("after", "update_block", [0, 65, -4]),
            ("after", "entity_visible", True),
            ("after", "entity_present", False),
            ("after", "section_revision", 1),
            ("movement", "held_ticks", 11),
            ("movement", "saved_feet", [0, 65, 0]),
            ("movement", "flushed", False),
            ("resource", "fallback", "d" * 64),
            ("reconnect", "feet", [0, 65, -2]),
            ("reconnect", "stale_frames", True),
        ):
            with self.subTest(field=field, key=key):
                manifest, captures = fixture()
                captures[2][field][key] = changed
                code, report = self.run_case(manifest, captures)
                self.assertEqual(code, 1, report)
                self.assertIn(f"capture 3 (kestrel) {field}.{key}", report)

    def test_replica_disagrees_within_opposite_baseline_tolerances(self):
        manifest, captures = fixture()
        captures[1]["spawn"]["feet"][0] = 1 / 32
        captures[2]["spawn"]["feet"][0] = -1 / 32
        code, report = self.run_case(manifest, captures)
        self.assertEqual(code, 1, report)
        self.assertIn("capture 3 (kestrel) spawn.feet[0]", report)

    def test_rejects_unbound_unknown_and_out_of_order_data(self):
        manifest, captures = fixture()
        for key, value in (("name", "sample"), ("fixture_sha256", "e" * 64),
                           ("input_sha256", "f" * 64), ("build_sha256", "4" * 64),
                           ("sequence", 2), ("role", "vanilla")):
            with self.subTest(key=key):
                bad = deepcopy(captures)
                bad[2][key] = value
                self.assertEqual(self.run_case(manifest, bad)[0], 2)

    def test_rejects_trailing_or_excessive_bytes(self):
        manifest, captures = fixture()
        for trailer in (b"{}", b" " * (1024 * 1024)):
            self.assertEqual(self.run_case(manifest, captures, trailer=trailer)[0], 2)


if __name__ == "__main__":
    unittest.main()
