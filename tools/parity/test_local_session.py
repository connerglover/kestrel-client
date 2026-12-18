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

from local_session import ROLES, main, validate_manifest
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


def client_traces(manifest, captures):
    digest = sha256(json.dumps(manifest).encode()).hexdigest()
    traces = []
    for capture in captures[1:3]:
        spawn = capture["spawn"]
        initial = {key: deepcopy(spawn[key]) for key in ("dimension", "mode", "feet", "facing")}
        initial.update(held_ticks=12, steps=12, released=True, corrections=0,
                       final_feet=capture["movement"]["saved_feet"].copy())
        end = capture["reconnect"]["feet"]
        reconnect = {**deepcopy(initial), "feet": end.copy(), "final_feet": end.copy(),
                     "held_ticks": 0, "steps": 0, "released": False}
        traces.append({"schema": 1, "evidence": "fixture", "manifest_sha256": digest,
                       "sequence": capture["sequence"], "initial": initial, "reconnect": reconnect})
    return traces


class LocalSessionTest(unittest.TestCase):
    def run_case(self, manifest, captures, *, trailer=b"", saves=(), frames=(), markers=None,
                 traces=(), resources=(), extra_args=()):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            manifest_path = root / "manifest.json"
            raw = json.dumps(manifest).encode()
            manifest_path.write_bytes(raw)
            paths = [str(manifest_path)]
            for index, capture in enumerate(captures):
                path = root / f"{index}.json"
                capture = {"manifest_sha256": sha256(raw).hexdigest(), **capture}
                path.write_bytes(json.dumps(capture).encode() + (trailer if index == 0 else b""))
                paths.append(str(path))
            output = StringIO()
            with redirect_stdout(output):
                paths.extend(extra_args)
                if saves:
                    paths.extend(["--saves", *saves])
                if frames:
                    paths.extend(["--frames", *frames])
                if resources:
                    paths.extend(["--resources", *resources])
                if markers is not None:
                    plan = root / "markers.json"
                    plan.write_bytes(markers if isinstance(markers, bytes) else json.dumps(markers).encode())
                    paths.extend(["--markers", str(plan)])
                if traces:
                    paths.append("--client-traces")
                    for index, trace in enumerate(traces):
                        path = root / f"private-trace-{index}.json"
                        path.write_bytes(trace if isinstance(trace, bytes) else json.dumps(trace).encode())
                        paths.append(str(path))
                code = main(paths)
            return code, output.getvalue()

    def test_client_traces_are_separate_from_server_saves(self):
        manifest, captures = fixture()
        traces = client_traces(manifest, captures)
        traces[0]["initial"]["facing"][0] += 360
        traces[1]["initial"]["final_feet"][2] += 1 / 32
        code, report = self.run_case(manifest, captures, traces=traces)
        self.assertEqual(code, 0, report)
        self.assertIn("Matched fixture records", report)
        self.assertIn("client traces checked", report)
        self.assertIn("no server saves checked", report)
        self.assertIn("Paired gameplay remains unverified", report)
        summary = self.run_case(manifest, captures)[1]
        self.assertNotIn("client traces checked", summary)
        self.assertIn("client traces absent", summary)

    def test_full_fixture_cannot_hide_missing_or_inconsistent_evidence(self):
        manifest, captures, folder, options = self.resource_fixture()
        saves = [f"private-{i}.dat" for i in range(8)]
        for index, name in enumerate(saves):
            raw = player((0, 65, -3 if index % 2 else 0), angle=(180, 0))
            (folder / name).write_bytes(gzip.compress(raw))
        traces = client_traces(manifest, captures)
        options.update(saves=saves, traces=traces)
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 0, report)
        self.assertIn("direct save positions checked", report)
        self.assertIn("client traces checked", report)
        self.assertIn("Paired gameplay remains unverified", report)

        for option, size in (("--client-traces", 2), ("--saves", 8), ("--frames", 8),
                             ("--resources", 8), ("--markers", 1)):
            with self.subTest(option=option):
                missing = [option] + ["private-missing"] * size
                code, report = self.run_case(manifest, captures, extra_args=missing, **options)
                self.assertEqual(code, 2, report)
                self.assertIn("duplicate " + option, report)
                self.assertNotIn("private-missing", report)

        traces[1]["reconnect"]["steps"] = 1
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 1, report)
        self.assertIn("client trace 3: reconnect.steps", report)
        traces[1]["reconnect"]["steps"] = 0
        # Keep both successful walk traces and all image evidence. A valid
        # after-save at the starting position contradicts the reported walk.
        (folder / saves[3]).write_bytes((folder / saves[2]).read_bytes())
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 2, report)
        self.assertIn("capture 2: invalid or inconsistent server saves", report)
        self.assertNotIn("private-", report)
        (folder / saves[3]).unlink()
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 2, report)
        self.assertIn("capture 2: invalid or inconsistent server saves", report)
        self.assertNotIn("private-", report)

    def test_client_trace_tolerances_cannot_hide_bad_travel(self):
        # Each value is individually near its capture, but the trace itself
        # must still show forward travel, a level lane and a stable reconnect.
        for start, end, reconnect, field in (
            ([0, 65, -.03], [0, 65, -.01], [0, 65, -.04], "initial.final_feet[2]"),
            ([0, 65, -.02], [0, 65, -.02], [0, 65, -.04], "initial.final_feet[2]"),
            ([0, 64.97, 0], [0, 65.03, -.04], [0, 65, -.04], "initial.final_feet[1]"),
            ([0, 65, 0], [0, 65, -.07], [0, 65, -.01], "reconnect.feet[2]"),
        ):
            with self.subTest(start=start, end=end):
                manifest, captures = fixture()
                for capture in captures:
                    capture["movement"]["saved_feet"] = capture["reconnect"]["feet"] = [0, 65, -.04]
                traces = client_traces(manifest, captures)
                traces[1]["initial"].update(feet=start, final_feet=end)
                traces[1]["reconnect"].update(feet=reconnect, final_feet=reconnect)
                code, report = self.run_case(manifest, captures, traces=traces)
                self.assertEqual(code, 1, report)
                self.assertIn(f"client trace 3: {field}", report)

    def test_reconnect_trace_is_directly_bound_to_saved_position(self):
        # The settled reconnect and final client positions may each be at
        # the tolerance limit. A second tolerance must not accumulate.
        for axis in range(3):
            with self.subTest(axis=axis):
                manifest, captures = fixture()
                captures[1]["reconnect"]["feet"][axis] += 1 / 32
                traces = client_traces(manifest, captures)
                traces[0]["initial"]["final_feet"][axis] += 1 / 32
                code, report = self.run_case(manifest, captures, traces=traces)
                self.assertEqual(code, 0, report)
                for key in ("feet", "final_feet"):
                    traces[0]["reconnect"][key][axis] += 1 / 32
                code, report = self.run_case(manifest, captures, traces=traces)
                self.assertEqual(code, 1, report)
                self.assertIn(f"client trace 2: reconnect.feet[{axis}]", report)

    def test_missing_inputs_do_not_disclose_paths(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        manifest, _ = fixture()
        plan = root / "manifest.json"
        plan.write_bytes(json.dumps(manifest).encode())
        missing = str(root / "private-observation.json")
        for first, context in ((missing, "manifest"), (str(plan), "capture 1")):
            output = StringIO()
            with redirect_stdout(output):
                code = main([first] + [missing] * 4)
            self.assertEqual(code, 2)
            self.assertIn(context, output.getvalue())
            self.assertNotIn(root.name, output.getvalue())
            self.assertNotIn("private-observation", output.getvalue())

    def test_client_trace_binding_and_shape(self):
        manifest, captures = fixture()
        traces = client_traces(manifest, captures)
        # The manifest must match byte-for-byte, even if only whitespace changes.
        changed = sha256(json.dumps(manifest, indent=2).encode()).hexdigest()
        for bad in (traces[::-1], traces[:1] * 2, [traces[0], b'{"schema":1,"schema":1}']):
            code, report = self.run_case(manifest, captures, traces=bad)
            self.assertEqual(code, 2, report)
            self.assertNotIn("private-trace", report)
        for part, key, value in (
            (None, "schema", True), (None, "sequence", 3.0),
            (None, "manifest_sha256", changed), (None, "evidence", "local-observation"),
            (None, "extra", 1), (None, "reconnect", None),
            ("initial", "extra", 1), ("initial", "feet", [0, 65]),
            ("initial", "facing", [0, 91]), ("initial", "mode", False),
            ("initial", "held_ticks", 12.0), ("initial", "released", 1),
            ("reconnect", "dimension", False), ("reconnect", "steps", False),
            ("reconnect", "final_feet", [False, 65, -3]), ("reconnect", "corrections", -1),
            ("reconnect", "released", None),
        ):
            with self.subTest(part=part, key=key):
                bad = deepcopy(traces)
                obj = bad[1] if part is None else bad[1][part]
                if value is None:
                    del obj[key]
                else:
                    obj[key] = value
                code, report = self.run_case(manifest, captures, traces=bad)
                self.assertEqual(code, 2, report)
                self.assertIn("Invalid evidence: client trace 3", report)

    def test_client_trace_session_divergences(self):
        manifest, captures = fixture()
        for part, key, value in (
            ("initial", "dimension", -1), ("initial", "mode", 1),
            ("initial", "feet", [1, 65, 0]), ("initial", "facing", [-178.75, 0]),
            ("initial", "held_ticks", 11), ("initial", "steps", 11),
            ("initial", "released", False), ("initial", "corrections", 1),
            ("initial", "final_feet", [0, 65, -2]),
            ("reconnect", "dimension", -1), ("reconnect", "mode", 1),
            ("reconnect", "feet", [0, 65, 0]), ("reconnect", "held_ticks", 1),
            ("reconnect", "steps", 1), ("reconnect", "released", True),
            ("reconnect", "corrections", 1), ("reconnect", "final_feet", [0, 65, -3.001]),
        ):
            with self.subTest(part=part, key=key):
                traces = client_traces(manifest, captures)
                traces[0][part][key] = value
                code, report = self.run_case(manifest, captures, traces=traces)
                self.assertEqual(code, 1, report)
                self.assertIn(f"Diverged at client trace 2: {part}.{key}", report)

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

    def test_matching_spectators_cannot_prove_a_walk(self):
        for mode in range(4):
            with self.subTest(mode=mode):
                manifest, captures = fixture()
                for capture in captures:
                    capture["spawn"]["mode"] = mode
                traces = client_traces(manifest, captures)
                code, report = self.run_case(manifest, captures, traces=traces)
                self.assertEqual(code, int(mode == 3), report)
                if mode == 3:
                    self.assertIn("capture 1 (vanilla) spawn.mode", report)

    def test_forward_lane_limits_cross_track_travel_in_records_and_traces(self):
        # Three blocks forward at one degree gives up to 0.0524 blocks
        # sideways, plus the ordinary 1/32-block position tolerance.
        for axis, yaw, cross in (("x", -90, 2), ("z", 0, 0)):
            for sign in (-1, 1):
                with self.subTest(axis=axis, sign=sign):
                    manifest, captures = fixture()
                    manifest.update(forward_axis=axis, forward_sign=1)
                    for capture in captures:
                        capture["spawn"]["facing"] = [yaw + (sign if axis == "x" else -sign), 0]
                        end = [3, 65, 3]
                        end[cross] = sign * .08
                        capture["movement"]["saved_feet"] = capture["reconnect"]["feet"] = end
                    traces = client_traces(manifest, captures)
                    code, report = self.run_case(manifest, captures, traces=traces)
                    self.assertEqual(code, 0, report)
                    # The trace stays within 1/32 of the record but crosses
                    # the lane bound on its own.
                    traces[0]["initial"]["feet"][cross] -= sign * .01
                    code, report = self.run_case(manifest, captures, traces=traces)
                    self.assertEqual(code, 1, report)
                    self.assertIn(f"client trace 2: initial.final_feet[{cross}]", report)
                    for capture in captures:
                        capture["movement"]["saved_feet"][cross] = sign * 99
                    code, report = self.run_case(manifest, captures)
                    self.assertEqual(code, 1, report)
                    self.assertIn(f"capture 1 (vanilla) movement.saved_feet[{cross}]", report)

    def test_all_cardinal_lanes(self):
        for axis, sign, yaw in (("x", 1, -90), ("x", -1, 90), ("z", 1, 0), ("z", -1, 180)):
            manifest, captures = fixture()
            manifest.update(forward_axis=axis, forward_sign=sign)
            end = [sign * 3, 65, 0] if axis == "x" else [0, 65, sign * 3]
            for capture in captures:
                capture["spawn"]["facing"] = [yaw, 0]
                capture["movement"]["saved_feet"] = capture["reconnect"]["feet"] = end
            traces = client_traces(manifest, captures)
            self.assertEqual(self.run_case(manifest, captures, traces=traces)[0], 0)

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

    def test_manifest_binds_exact_plan_bytes_in_every_capture(self):
        manifest, captures = fixture()
        plan = b'{"schema":1,"width":2,"height":1,"marker":[0,0,1,1],"update":[1,0,1,1]}'
        names = [f"unused{i}.png" for i in range(8)]
        original_manifest_sha256 = sha256(json.dumps(manifest).encode()).hexdigest()
        code, report = self.run_case(manifest, captures, frames=names, markers=plan)
        self.assertEqual(code, 2, report)
        self.assertIn("--markers requires manifest.marker_plan_sha256", report)
        manifest["marker_plan_sha256"] = sha256(plan).hexdigest()
        for frames in ((), names):
            code, report = self.run_case(manifest, captures, frames=frames)
            self.assertEqual(code, 2, report)
            self.assertIn("manifest.marker_plan_sha256 requires --markers and --frames", report)
        for changed_plan in (plan + b"\n", plan.replace(b'"marker":[0', b'"marker":[1')):
            code, report = self.run_case(manifest, captures, frames=names, markers=changed_plan)
            self.assertEqual(code, 2, report)
            self.assertIn("marker plan SHA-256 differs from manifest", report)
        for index in range(4):
            bad = deepcopy(captures)
            bad[index]["manifest_sha256"] = original_manifest_sha256
            code, report = self.run_case(manifest, bad, frames=names, markers=plan)
            self.assertEqual(code, 2, report)
            self.assertIn(f"capture {index + 1}: capture.manifest_sha256", report)
        for invalid_hash in (None, "", "A" * 64):
            bad_manifest = {**manifest, "marker_plan_sha256": invalid_hash}
            code, report = self.run_case(bad_manifest, captures, frames=names, markers=plan)
            self.assertEqual(code, 2, report)
            self.assertIn("Invalid evidence: manifest.marker_plan_sha256", report)

    def test_plan_requires_frames_and_strict_disjoint_rectangles(self):
        manifest, captures = fixture()
        plan = {"schema": 1, "width": 2, "height": 2, "marker": [0, 0, 2, 1], "update": [0, 1, 2, 1]}
        code, report = self.run_case(manifest, captures, markers=plan)
        self.assertEqual(code, 2, report)
        self.assertIn("--markers requires --frames", report)
        names = [f"unused{i}.png" for i in range(8)]
        for bad, error in (
            (b'{"schema":1,"schema":1}', "marker plan JSON"),
            (b' ' * (1024 * 1024 + 1), "marker plan JSON"),
            ({**plan, "extra": 0}, "marker plan fields"),
            ({**plan, "schema": True}, "marker plan schema"),
            ({**plan, "height": 8193}, "marker plan height"),
            ({**plan, "width": 8192, "height": 8192}, "marker plan pixel limit"),
            ({**plan, "marker": [0, 0, 1]}, "marker rectangle"),
            ({**plan, "marker": [0, 0, 0, 1]}, "marker rectangle"),
            ({**plan, "marker": [0, -1, 1, 1]}, "marker rectangle"),
            ({**plan, "update": [1, 1, 2, 1]}, "update rectangle"),
            ({**plan, "update": [0, 1.0, 2, 1]}, "update rectangle"),
            ({**plan, "update": [0, 0, 2, 2]}, "rectangles overlap"),
        ):
            with self.subTest(error=error):
                raw = bad if isinstance(bad, bytes) else json.dumps(bad).encode()
                bound = {**manifest, "marker_plan_sha256": sha256(raw).hexdigest()}
                code, report = self.run_case(bound, captures, frames=names, markers=raw)
                self.assertEqual(code, 2, report)
                self.assertIn(error, report)

    def test_markers_bind_pixels_after_consistent_file_hash_edits(self):
        manifest, captures = fixture()
        plan = {"schema": 1, "width": 3, "height": 1, "marker": [0, 0, 1, 1], "update": [1, 0, 1, 1]}
        marker_rgb = b"abc"
        before_rgb, after_rgb = b"123", b"456"
        manifest["marker"] = sha256(marker_rgb).hexdigest()
        manifest["before"]["block"] = sha256(before_rgb).hexdigest()
        manifest["after"]["block"] = sha256(after_rgb).hexdigest()
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("server_motion.ROOT", root))
        folder = root / "out" / "local-189"
        folder.mkdir(parents=True)
        names = [f"private{i}.png" for i in range(8)]

        def retain(index, data):
            stage = ("before", "after")[index % 2]
            (folder / names[index]).write_bytes(data)
            captures[index // 2][stage]["frame_sha256"] = sha256(data).hexdigest()

        for index in range(8):
            stage = ("before", "after")[index % 2]
            captures[index // 2]["reconnect"]["marker"] = manifest["marker"]
            captures[index // 2][stage].update(marker=manifest["marker"], block=manifest[stage]["block"])
            update_rgb = (before_rgb, after_rgb)[index % 2]
            outside_rgb = bytes([index, 12, 34])
            data = (png(width=3, color=6, rows=b"\0" + marker_rgb + b"\xff" + update_rgb
                        + b"\xff" + outside_rgb + b"\0") if index % 2 else
                    png(width=3, rows=b"\0" + marker_rgb + update_rgb + outside_rgb))
            retain(index, data)
        raw_plan = json.dumps(plan).encode()
        bound_manifest = {**manifest, "marker_plan_sha256": sha256(raw_plan).hexdigest()}
        code, report = self.run_case(bound_manifest, captures, frames=names, markers=raw_plan)
        self.assertEqual(code, 0, report)
        self.assertIn("marker and update rectangle RGB digests checked", report)

        for index in range(8):
            stage = ("before", "after")[index % 2]
            path = folder / names[index]
            original = path.read_bytes()
            for bad, reason in (
                (b"\0xyz" + (before_rgb, after_rgb)[index % 2] + b"qrs", "marker rectangle"),
                (b"\0" + marker_rgb + (after_rgb, before_rgb)[index % 2] + b"qrs", "update rectangle"),
            ):
                with self.subTest(index=index, reason=reason):
                    retain(index, png(width=3, rows=bad))
                    self.assertEqual(self.run_case(manifest, captures, frames=names)[0], 0)
                    code, report = self.run_case(bound_manifest, captures, frames=names,
                                                 markers=raw_plan)
                    self.assertEqual(code, 2, report)
                    self.assertIn(f"capture {index // 2 + 1} {stage}: {reason}", report)
                    self.assertNotIn("private", report)
            retain(index, original)

        retain(7, png(width=3, color=6,
                      rows=b"\0" + marker_rgb + b"\xff" + after_rgb + b"\xfe" + b"qrs\0"))
        code, report = self.run_case(bound_manifest, captures, frames=names, markers=raw_plan)
        self.assertEqual(code, 2, report)
        self.assertIn("capture 4 after: update rectangle has non-opaque pixels", report)
        larger = json.dumps({**plan, "width": 4}).encode()
        bound_manifest["marker_plan_sha256"] = sha256(larger).hexdigest()
        code, report = self.run_case(bound_manifest, captures, frames=names, markers=larger)
        self.assertEqual(code, 2, report)
        self.assertIn("capture 1 before: retained PNG dimensions", report)

    def resource_fixture(self):
        manifest, captures = fixture()
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("server_motion.ROOT", root))
        folder = root / "out" / "local-189"
        folder.mkdir(parents=True)
        plan = {"schema": 1, "width": 2, "height": 1, "marker": [0, 0, 1, 1], "update": [1, 0, 1, 1]}
        manifest["marker_plan_sha256"] = sha256(json.dumps(plan).encode()).hexdigest()
        manifest["marker"] = sha256(b"abc").hexdigest()
        manifest["before"]["block"] = manifest["fallback"] = sha256(b"old").hexdigest()
        manifest["after"]["block"] = sha256(b"new").hexdigest()
        manifest["resource"] = sha256(b"alt").hexdigest()
        frames, resources = [], []
        for capture in captures:
            capture["reconnect"]["marker"] = manifest["marker"]
            capture["resource"].update(marker=manifest["resource"], fallback=manifest["fallback"])
            for stage, rgb in (("before", b"old"), ("after", b"new"),
                               ("override", b"alt"), ("fallback", b"old")):
                name = f"private-{capture['sequence']}-{stage}.png"
                data = png(width=2, rows=b"\0abc" + rgb)
                (folder / name).write_bytes(data)
                digest = sha256(data).hexdigest()
                if stage in ("before", "after"):
                    frames.append(name)
                    capture[stage].update(marker=manifest["marker"], block=manifest[stage]["block"],
                                          frame_sha256=digest)
                else:
                    resources.append(name)
                    capture["resource"][stage + "_sha256"] = digest
        return manifest, captures, folder, {"frames": frames, "markers": plan, "resources": resources}

    def test_resource_frames_require_complete_bindings_and_options(self):
        manifest, captures, _, options = self.resource_fixture()
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 0, report)
        self.assertIn("resource override and fallback RGB checked", report)
        self.assertNotIn("no resource frames checked", report)
        for option in options:
            with self.subTest(missing=option):
                reduced = options.copy()
                del reduced[option]
                # Without a plan digest the resource option must still require markers.
                unbound = manifest.copy()
                if option == "markers":
                    del unbound["marker_plan_sha256"]
                code, report = self.run_case(unbound, captures, **reduced)
                self.assertEqual(code, 2, report)
        for key in ("override_sha256", "fallback_sha256"):
            for value in (None, True, "e" * 64):
                with self.subTest(key=key, value=value):
                    bad = deepcopy(captures)
                    if value is None:
                        del bad[-1]["resource"][key]
                    else:
                        bad[-1]["resource"][key] = value
                    code, report = self.run_case(manifest, bad, **options)
                    self.assertEqual(code, 2, report)
                    self.assertNotIn("private-", report)
        for capture in captures:
            for key in ("override_sha256", "fallback_sha256"):
                del capture["resource"][key]
        self.assertEqual(self.run_case(manifest, captures, **options)[0], 2)
        del options["resources"]
        code, report = self.run_case(manifest, captures, **options)
        self.assertEqual(code, 0, report)
        self.assertIn("no resource frames checked", report)

    def test_resource_paths_are_private_and_distinct_even_for_identical_pixels(self):
        manifest, captures, _, options = self.resource_fixture()
        # The fallback bytes exactly equal the before image in all four pairs.
        for alias in (options["frames"][0], options["frames"][0].upper(),
                      options["resources"][1], "private-missing.png"):
            with self.subTest(alias=alias):
                names = options["resources"][:-1] + [alias]
                code, report = self.run_case(manifest, captures, **{**options, "resources": names})
                self.assertEqual(code, 2, report)
                self.assertNotIn("private-", report.lower())
                if alias != "private-missing.png":
                    self.assertIn("expected separate frame files", report)

    def test_resource_rgb_rejects_edits_even_after_png_rehash(self):
        manifest, captures, folder, options = self.resource_fixture()
        for index, name in enumerate(options["resources"]):
            stage = ("override", "fallback")[index % 2]
            path = folder / name
            original = path.read_bytes()
            key = stage + "_sha256"
            resource = captures[index // 2]["resource"]
            for marker, update in ((b"xyz", (b"alt", b"old")[index % 2]),
                                   (b"abc", (b"old", b"alt")[index % 2])):
                with self.subTest(index=index, marker=marker, update=update):
                    data = png(width=2, rows=b"\0" + marker + update)
                    path.write_bytes(data)
                    resource[key] = sha256(data).hexdigest()
                    code, report = self.run_case(manifest, captures, **options)
                    self.assertEqual(code, 2, report)
                    rectangle = "marker" if marker != b"abc" else "update"
                    self.assertIn(f"capture {index // 2 + 1} resource {stage}: "
                                  f"{rectangle} rectangle RGB digest differs", report)
                    self.assertNotIn("private-", report)
            path.write_bytes(original)
            resource[key] = sha256(original).hexdigest()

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
            ("movement", "settled", False),
            ("movement", "corrected_to_start", True),
            ("movement", "saved_feet", [0, 65, 0]),
            ("movement", "flushed", False),
            ("resource", "fallback", "d" * 64),
            ("reconnect", "server_leave", False),
            ("reconnect", "fresh_login", False),
            ("reconnect", "dimension", 1),
            ("reconnect", "marker", "d" * 64),
            ("reconnect", "feet", [0, 65, -2]),
            ("reconnect", "stale_entities", True),
            ("reconnect", "stale_bindings", True),
            ("reconnect", "stale_frames", True),
        ):
            with self.subTest(field=field, key=key):
                manifest, captures = fixture()
                captures[2][field][key] = changed
                code, report = self.run_case(manifest, captures)
                self.assertEqual(code, 1, report)
                self.assertIn(f"capture 3 (kestrel) {field}.{key}", report)

    def test_join_movement_and_reconnect_require_complete_typed_evidence(self):
        manifest, captures = fixture()
        for section in ("spawn", "movement", "reconnect"):
            for field in captures[-1][section]:
                with self.subTest(section=section, field=field):
                    bad = deepcopy(captures)
                    del bad[-1][section][field]
                    code, report = self.run_case(manifest, bad)
                    self.assertEqual(code, 2, report)
                    self.assertIn(f"capture 4: {section} fields", report)
        for section, field, value in (("spawn", "accepted", 1), ("spawn", "mode", False),
                                      ("movement", "flushed", 1), ("movement", "held_ticks", 12.0),
                                      ("reconnect", "fresh_login", "true"),
                                      ("reconnect", "stale_frames", 0),
                                      ("reconnect", "feet", [0, 65, True])):
            with self.subTest(section=section, field=field):
                bad = deepcopy(captures)
                bad[0][section][field] = value
                code, report = self.run_case(manifest, bad)
                self.assertEqual(code, 2, report)
                self.assertIn("capture 1", report)

    def test_update_block_must_fit_protocol_height(self):
        manifest, captures = fixture()
        for y, expected in ((0, 0), (255, 0), (-1, 2), (256, 2)):
            with self.subTest(y=y):
                # The records all agree with the frozen coordinate.
                manifest["update_block"][1] = y
                code, report = self.run_case(manifest, captures)
                self.assertEqual(code, expected, report)
        manifest["update_block"][1] = 65
        captures[1]["after"]["update_block"] = [1, 256, -4]
        code, report = self.run_case(manifest, captures)
        self.assertEqual(code, 2, report)
        self.assertIn("capture 2: after.update_block", report)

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

    def test_stock_server_pin_for_observation_manifests_only(self):
        # Validate the manifest in isolation. No captures are supplied.
        manifest, _ = fixture()
        validate_manifest(manifest)
        manifest["evidence"] = "local-observation"
        with self.assertRaisesRegex(ValueError, "manifest.server_build_sha256"):
            validate_manifest(manifest)
        manifest["server_build_sha256"] = "c18e4245073aaff580eb7359902f0251436568b1647a9e443a924cdb73fa8312"
        validate_manifest(manifest)

    def test_rejects_trailing_or_excessive_bytes(self):
        manifest, captures = fixture()
        for trailer in (b"{}", b" " * (1024 * 1024)):
            self.assertEqual(self.run_case(manifest, captures, trailer=trailer)[0], 2)


if __name__ == "__main__":
    unittest.main()
