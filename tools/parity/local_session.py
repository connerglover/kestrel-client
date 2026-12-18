"""Compare four anonymized local 1.8.9 observation records offline.

Usage: local_session.py MANIFEST VANILLA KESTREL KESTREL_REPEAT VANILLA_REPEAT
Append --saves BEFORE1 AFTER1 ... BEFORE4 AFTER4 for direct position checks.
Use distinct plain .dat filenames under out/local-189 in capture order.
Append --frames BEFORE1 AFTER1 ... BEFORE4 AFTER4 for retained PNG checks.
Supply distinct plain .png filenames under out/local-189 in capture order.
Only noninterlaced 8-bit RGB/RGBA with IHDR, IDAT+ and IEND are supported.
Add --markers PATH with --frames to compare RGB rectangle SHA-256 digests.
Freeze the local marker plan and put its SHA-256 in manifest.marker_plan_sha256.
With --markers, add --resources OVERRIDE1 FALLBACK1 ... OVERRIDE4 FALLBACK4
to check the unchanged landmark and the pack tile in the update rectangle.
Append --client-traces TRACE2 TRACE3 to check the two Kestrel client traces.
Supply each evidence option once. Partial checks leave paired play unverified.
Client traces and record-only comparisons cannot establish server movement.
See the test fixture for the v1 JSON shape. Freeze the manifest before capture.
Local observations must name the stock server SHA-256 pinned in docs/matrix.md.
The digests identify the claimed server snapshot, input and artifacts. The
manifest digest in each capture binds the exact manifest bytes. The tool
checks retained bytes only when requested. Verify origin and visuals separately.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import zlib

if __package__:
    from . import frame_evidence, server_motion
else:
    import frame_evidence, server_motion


MAX_BYTES = 1024 * 1024
ROLES = ("vanilla", "kestrel", "kestrel", "vanilla")
STOCK_SERVER_SHA256 = "c18e4245073aaff580eb7359902f0251436568b1647a9e443a924cdb73fa8312"
POSITION_TOLERANCE = 1 / 32
ANGLE_TOLERANCE = 1


class Divergence(ValueError):
    """A structurally valid observation disagrees with a requirement."""


def require(condition, field):
    if not condition:
        raise ValueError(field)


def match(actual, expected, field):
    if actual != expected:
        raise Divergence(f"{field}: expected {expected!r}, got {actual!r}")


def fields(obj, keys, field):
    require(type(obj) is dict and set(obj) == set(keys.split()), field)


def digest(value, field):
    require(type(value) is str and re.fullmatch("[0-9a-f]{64}", value), field)


def integer(value, lower, upper, field):
    require(type(value) is int and lower <= value <= upper, field)


def vector(value, size, limit, field):
    require(type(value) is list and len(value) == size, field)
    for item in value:
        require(type(item) in (int, float) and -limit <= item <= limit, field)


def update_block(value, field):
    # Match the block height admitted by the protocol 47 change decoder.
    require(type(value) is list and len(value) == 3, field)
    x, y, z = value
    integer(x, -30_000_000, 30_000_000, field)
    integer(y, 0, 255, field)
    integer(z, -30_000_000, 30_000_000, field)


def unique_object(items):
    obj = dict(items)
    require(len(obj) == len(items), "duplicate JSON key")
    return obj


def reject_constant(_):
    raise ValueError("non-finite JSON constant")


def read(path):
    with path.open("rb") as stream:
        raw = stream.read(MAX_BYTES + 1)
    require(len(raw) <= MAX_BYTES, "JSON exceeds size limit")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object,
                      parse_constant=reject_constant), hashlib.sha256(raw).hexdigest()


def validate_marker_plan(data):
    fields(data, "schema width height marker update", "marker plan fields")
    integer(data["schema"], 1, 1, "marker plan schema")
    for key in ("width", "height"):
        integer(data[key], 1, frame_evidence.MAX_DIMENSION, f"marker plan {key}")
    width, height = data["width"], data["height"]
    require(width * height <= frame_evidence.MAX_PIXELS, "marker plan pixel limit")
    for key in ("marker", "update"):
        field = f"{key} rectangle"
        rect = data[key]
        require(type(rect) is list and len(rect) == 4, field)
        x, y, w, h = rect
        integer(x, 0, width - 1, field)
        integer(y, 0, height - 1, field)
        integer(w, 1, width - x, field)
        integer(h, 1, height - y, field)
    mx, my, mw, mh = data["marker"]
    ux, uy, uw, uh = data["update"]
    require(mx + mw <= ux or ux + uw <= mx or my + mh <= uy or uy + uh <= my,
            "marker and update rectangles overlap")


def validate_manifest(data):
    keys = ("schema target evidence fixture_sha256 input_sha256 server_build_sha256 "
            "builds observers forward_axis forward_sign marker update_block "
            "before after resource fallback")
    if type(data) is dict and "marker_plan_sha256" in data:
        keys += " marker_plan_sha256"
        digest(data["marker_plan_sha256"], "manifest.marker_plan_sha256")
    fields(data, keys, "manifest fields")
    integer(data["schema"], 1, 1, "manifest.schema")
    require(data["target"] == "1.8.9", "manifest.target")
    require(data["evidence"] in ("fixture", "local-observation"), "manifest.evidence")
    for field in ("fixture_sha256", "input_sha256", "server_build_sha256", "marker",
                  "resource", "fallback"):
        digest(data[field], f"manifest.{field}")
    if data["evidence"] == "local-observation":
        require(data["server_build_sha256"] == STOCK_SERVER_SHA256,
                "manifest.server_build_sha256 differs from the pinned stock 1.8.9 server")
    require(data["resource"] != data["fallback"], "distinct resource marker")
    for field in ("builds", "observers"):
        fields(data[field], "vanilla kestrel", f"manifest.{field}")
        for role, value in data[field].items():
            digest(value, f"manifest.{field}.{role}")
    require(data["builds"]["vanilla"] != data["builds"]["kestrel"], "distinct builds")
    require(data["forward_axis"] in ("x", "z"), "manifest.forward_axis")
    integer(data["forward_sign"], -1, 1, "manifest.forward_sign")
    require(data["forward_sign"] != 0, "manifest.forward_sign")
    update_block(data["update_block"], "manifest.update_block")
    for stage in ("before", "after"):
        validate_visible(data[stage], f"manifest.{stage}")
    require(data["before"]["block"] != data["after"]["block"], "distinct block states")
    require(data["before"]["entity_present"] and data["after"]["entity_present"],
            "stationary entity required")


def validate_visible(data, field):
    fields(data, "block entity_present entity_visible", field)
    digest(data["block"], f"{field}.block")
    require(type(data["entity_present"]) is bool, f"{field}.entity_present")
    require(type(data["entity_visible"]) is bool, f"{field}.entity_visible")
    require(not data["entity_visible"] or data["entity_present"], f"{field}.entity_present")


def validate(data, role, sequence, manifest, manifest_sha256, *, resource_frames=False):
    fields(data, "schema role sequence manifest_sha256 build_sha256 observer_sha256 "
                 "server_build_sha256 fixture_sha256 input_sha256 spawn before after "
                 "movement resource reconnect", "capture fields")
    integer(data["schema"], 1, 1, "capture.schema")
    require(data["role"] == role, "capture.role")
    integer(data["sequence"], sequence, sequence, "capture.sequence")
    expected = {
        "manifest_sha256": manifest_sha256,
        "build_sha256": manifest["builds"][role],
        "observer_sha256": manifest["observers"][role],
        **{key: manifest[key] for key in ("server_build_sha256", "fixture_sha256",
                                        "input_sha256")},
    }
    for key, value in expected.items():
        require(data[key] == value, f"capture.{key}")
    spawn = data["spawn"]
    fields(spawn, "accepted dimension mode feet facing", "spawn fields")
    integer(spawn["dimension"], -1, 1, "spawn.dimension")
    integer(spawn["mode"], 0, 3, "spawn.mode")
    vector(spawn["feet"], 3, 30_000_000, "spawn.feet")
    vector(spawn["facing"], 2, 360_000, "spawn.facing")
    require(-90 <= spawn["facing"][1] <= 90, "spawn.pitch")
    for stage in ("before", "after"):
        visible = data[stage]
        keys = "block entity_present entity_visible marker update_block frame_sha256"
        if role == "kestrel":
            keys += " section_revision entity_revision"
        fields(visible, keys, f"{stage} fields")
        validate_visible({key: visible[key] for key in ("block", "entity_present", "entity_visible")}, stage)
        update_block(visible["update_block"], f"{stage}.update_block")
        for key in ("marker", "frame_sha256"):
            digest(visible[key], f"{stage}.{key}")
        if role == "kestrel":
            for key in ("section_revision", "entity_revision"):
                integer(visible[key], 1, 2**63 - 1, f"{stage}.{key}")

    movement = data["movement"]
    fields(movement, "held_ticks settled saved_feet corrected_to_start flushed", "movement fields")
    integer(movement["held_ticks"], 0, 2**31 - 1, "movement.held_ticks")
    vector(movement["saved_feet"], 3, 30_000_000, "movement.saved_feet")

    keys = "marker fallback"
    if resource_frames:
        keys += " override_sha256 fallback_sha256"
    fields(data["resource"], keys, "resource fields (include both PNG hashes only with --resources)")
    for key, value in data["resource"].items():
        digest(value, f"resource.{key}")

    reconnect = data["reconnect"]
    fields(reconnect, "server_leave fresh_login dimension marker feet "
                      "stale_entities stale_bindings stale_frames", "reconnect fields")
    integer(reconnect["dimension"], -1, 1, "reconnect.dimension")
    vector(reconnect["feet"], 3, 30_000_000, "reconnect.feet")
    digest(reconnect["marker"], "reconnect.marker")

    for obj, keys in ((spawn, "accepted"), (movement, "settled corrected_to_start flushed"),
                      (reconnect, "server_leave fresh_login stale_entities stale_bindings stale_frames")):
        for key in keys.split():
            require(type(obj[key]) is bool, key)


def near(actual, expected, tolerance, field, wrap=False):
    for index, (observed, reference) in enumerate(zip(actual, expected)):
        delta = observed - reference
        if wrap and index == 0:
            delta = (delta + 180) % 360 - 180
        if abs(delta) > tolerance:
            raise Divergence(f"{field}[{index}]: expected {reference} +/- {tolerance}, got {observed}")


def compare(manifest, captures):
    prior = []
    for subject in captures:
        context = f"capture {subject['sequence']} ({subject['role']})"
        try:
            for reference in prior or [subject]:
                compare_capture(manifest, reference, subject)
            prior.append(subject)
        except Divergence as error:
            raise Divergence(f"{context} {error}") from error


def check_lane(manifest, spawn, end, stage, endpoint):
    if spawn["mode"] == 3:
        raise Divergence(f"{stage}.mode: spectator movement cannot establish a grounded walk")
    axis = {"x": 0, "z": 2}[manifest["forward_axis"]]
    yaw = {("x", 1): -90, ("x", -1): 90, ("z", 1): 0, ("z", -1): 180}
    near(spawn["facing"][:1], [yaw[manifest["forward_axis"], manifest["forward_sign"]]],
         ANGLE_TOLERANCE, f"{stage}.facing", wrap=True)
    if abs(end[1] - spawn["feet"][1]) > POSITION_TOLERANCE:
        raise Divergence(f"{endpoint}[1]: expected a level lane")
    travel = (end[axis] - spawn["feet"][axis]) * manifest["forward_sign"]
    # An apparent advance within the spawn observation error could be stationary.
    if travel <= POSITION_TOLERANCE:
        raise Divergence(f"{endpoint}[{axis}]: expected forward travel beyond spawn tolerance, got {travel}")
    # The admitted yaw error permits some lateral drift as the walk gets
    # longer. Apply the same position tolerance as for vertical drift.
    sideways = 2 - axis
    limit = travel * math.tan(math.radians(ANGLE_TOLERANCE)) + POSITION_TOLERANCE
    if abs(end[sideways] - spawn["feet"][sideways]) > limit:
        raise Divergence(f"{endpoint}[{sideways}]: excessive lateral travel for a straight walk")


def compare_capture(manifest, reference, subject):
    spawn = subject["spawn"]
    match(spawn["accepted"], True, "spawn.accepted")
    for key in ("dimension", "mode"):
        match(spawn[key], reference["spawn"][key], f"spawn.{key}")
    near(spawn["feet"], reference["spawn"]["feet"], POSITION_TOLERANCE, "spawn.feet")
    near(spawn["facing"], reference["spawn"]["facing"], ANGLE_TOLERANCE, "spawn.facing", wrap=True)
    for stage in ("before", "after"):
        for key, expected in manifest[stage].items():
            match(subject[stage][key], expected, f"{stage}.{key}")
        match(subject[stage]["marker"], manifest["marker"], f"{stage}.marker")
        match(subject[stage]["update_block"], manifest["update_block"], f"{stage}.update_block")
    if subject["before"]["frame_sha256"] == subject["after"]["frame_sha256"]:
        raise Divergence("after.frame_sha256: expected a changed visible frame")
    if subject["role"] == "kestrel":
        if subject["after"]["section_revision"] <= subject["before"]["section_revision"]:
            raise Divergence("after.section_revision: expected a newer submitted section")
        if subject["after"]["entity_revision"] < subject["before"]["entity_revision"]:
            raise Divergence("after.entity_revision: expected a current submitted entity")
    movement = subject["movement"]
    match(movement["held_ticks"], 12, "movement.held_ticks")
    match(movement["settled"], True, "movement.settled")
    match(movement["flushed"], True, "movement.flushed")
    match(movement["corrected_to_start"], False, "movement.corrected_to_start")
    check_lane(manifest, spawn, movement["saved_feet"], "spawn", "movement.saved_feet")
    near(movement["saved_feet"], reference["movement"]["saved_feet"], POSITION_TOLERANCE,
         "movement.saved_feet")
    match(subject["resource"]["marker"], manifest["resource"], "resource.marker")
    match(subject["resource"]["fallback"], manifest["fallback"], "resource.fallback")
    reconnect = subject["reconnect"]
    for key in ("server_leave", "fresh_login"):
        match(reconnect[key], True, f"reconnect.{key}")
    match(reconnect["dimension"], spawn["dimension"], "reconnect.dimension")
    match(reconnect["marker"], manifest["marker"], "reconnect.marker")
    near(reconnect["feet"], movement["saved_feet"], POSITION_TOLERANCE, "reconnect.feet")
    for key in ("stale_entities", "stale_bindings", "stale_frames"):
        match(reconnect[key], False, f"reconnect.{key}")


def verify_client_trace(trace, capture, manifest):
    """Compare one client trace to a validated Kestrel capture."""
    fields(trace, "schema evidence manifest_sha256 sequence initial reconnect",
           "client trace fields")
    integer(trace["schema"], 1, 1, "client trace.schema")
    require(trace["evidence"] in ("fixture", "local-observation")
            and trace["evidence"] == manifest["evidence"], "client trace.evidence")
    digest(trace["manifest_sha256"], "client trace.manifest_sha256")
    require(trace["manifest_sha256"] == capture["manifest_sha256"],
            "client trace.manifest_sha256")
    integer(trace["sequence"], 2, 3, "client trace.sequence")
    require(trace["sequence"] == capture["sequence"], "client trace.sequence")

    for stage in ("initial", "reconnect"):
        session = trace[stage]
        fields(session, "dimension mode feet facing held_ticks steps released corrections final_feet",
               f"{stage} fields")
        integer(session["dimension"], -1, 1, f"{stage}.dimension")
        integer(session["mode"], 0, 3, f"{stage}.mode")
        for key in ("feet", "final_feet"):
            vector(session[key], 3, 30_000_000, f"{stage}.{key}")
        vector(session["facing"], 2, 360_000, f"{stage}.facing")
        require(-90 <= session["facing"][1] <= 90, f"{stage}.pitch")
        for key in ("held_ticks", "steps", "corrections"):
            integer(session[key], 0, 2**31 - 1, f"{stage}.{key}")
        require(type(session["released"]) is bool, f"{stage}.released")

    initial = trace["initial"]
    spawn = capture["spawn"]
    for key in ("dimension", "mode"):
        match(initial[key], spawn[key], f"initial.{key}")
    near(initial["feet"], spawn["feet"], POSITION_TOLERANCE, "initial.feet")
    near(initial["facing"], spawn["facing"], ANGLE_TOLERANCE, "initial.facing", wrap=True)
    match(initial["held_ticks"], 12, "initial.held_ticks")
    match(initial["steps"], 12, "initial.steps")
    match(initial["released"], True, "initial.released")
    match(initial["corrections"], 0, "initial.corrections")
    check_lane(manifest, initial, initial["final_feet"], "initial", "initial.final_feet")
    near(initial["final_feet"], capture["movement"]["saved_feet"], POSITION_TOLERANCE,
         "initial.final_feet")

    reconnect = trace["reconnect"]
    match(reconnect["dimension"], capture["reconnect"]["dimension"], "reconnect.dimension")
    match(reconnect["dimension"], initial["dimension"], "reconnect.dimension")
    match(reconnect["mode"], initial["mode"], "reconnect.mode")
    near(reconnect["feet"], capture["reconnect"]["feet"], POSITION_TOLERANCE, "reconnect.feet")
    near(reconnect["feet"], initial["final_feet"], POSITION_TOLERANCE, "reconnect.feet")
    # Neither nearby observation can stand in for the saved position itself.
    near(reconnect["feet"], capture["movement"]["saved_feet"], POSITION_TOLERANCE,
         "reconnect.feet")
    for key in ("held_ticks", "steps", "corrections"):
        match(reconnect[key], 0, f"reconnect.{key}")
    match(reconnect["released"], False, "reconnect.released")
    match(reconnect["final_feet"], reconnect["feet"], "reconnect.final_feet")


class EvidenceOnce(argparse.Action):
    """Reject superseded files before opening any evidence."""

    def __call__(self, parser, namespace, values, option_string=None):
        if getattr(namespace, self.dest) is not None:
            raise ValueError(f"duplicate {self.option_strings[0]} evidence option")
        setattr(namespace, self.dest, values)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("captures", nargs=4, type=Path)
    parser.add_argument("--saves", action=EvidenceOnce, nargs=8, metavar="FILE",
                        help="four before/after server save pairs in capture order")
    parser.add_argument("--frames", action=EvidenceOnce, nargs=8, metavar="FILE",
                        help="four before/after retained PNG pairs in capture order")
    parser.add_argument("--markers", action=EvidenceOnce, type=Path, metavar="PATH",
                        help="frozen marker rectangle plan (requires --frames)")
    parser.add_argument("--resources", action=EvidenceOnce, nargs=8, metavar="FILE",
                        help="four override/fallback PNG pairs in capture order (requires --markers)")
    parser.add_argument("--client-traces", action=EvidenceOnce, nargs=2, type=Path, metavar="PATH",
                        help="client traces for the Kestrel captures at sequences 2 and 3")
    try:
        args = parser.parse_args(argv)
        require(args.markers is None or args.frames, "--markers requires --frames")
        if args.resources:
            require(args.markers is not None, "--resources requires --markers and --frames")
            require(len({name.casefold() for name in args.frames + args.resources}) == 16,
                    "expected separate frame files for all before, after, override and fallback captures")
        try:
            manifest, manifest_sha256 = read(args.manifest)
        except OSError:
            raise ValueError("could not read manifest JSON") from None
        validate_manifest(manifest)
        expected_plan_sha256 = manifest.get("marker_plan_sha256")
        if expected_plan_sha256 is not None:
            require(args.markers is not None, "manifest.marker_plan_sha256 requires --markers and --frames")
        marker_plan = None
        if args.markers is not None:
            require(expected_plan_sha256 is not None, "--markers requires manifest.marker_plan_sha256")
            try:
                marker_plan, plan_sha256 = read(args.markers)
            except (ValueError, OSError, RecursionError):
                raise ValueError("could not read marker plan JSON") from None
            require(plan_sha256 == expected_plan_sha256, "marker plan SHA-256 differs from manifest")
            validate_marker_plan(marker_plan)
        captures = []
        for sequence, (path, role) in enumerate(zip(args.captures, ROLES), start=1):
            try:
                capture, _ = read(path)
                validate(capture, role, sequence, manifest, manifest_sha256,
                         resource_frames=bool(args.resources))
            except OSError:
                raise ValueError(f"capture {sequence}: could not read capture JSON") from None
            except ValueError as error:
                raise ValueError(f"capture {sequence}: {error}") from error
            captures.append(capture)
        compare(manifest, captures)
        if args.frames:
            frame_evidence.verify_frames(args.frames, captures, marker_plan)
        if args.resources:
            frame_evidence.verify_resources(args.resources, captures, marker_plan)
        if args.saves:
            require(len(set(name.casefold() for name in args.saves)) == 8,
                    "expected separate save files per capture")
            baseline = None
            for index, capture in enumerate(captures):
                before, after = args.saves[2 * index:2 * index + 2]
                try:
                    fingerprint = server_motion.verify_capture(before, after, manifest, capture)
                    if baseline is None:
                        baseline = fingerprint
                    require(fingerprint == baseline, "different initial player state")
                except (ValueError, OSError, zlib.error):
                    raise ValueError(f"capture {index + 1}: invalid or inconsistent server saves") from None
        if args.client_traces:
            for path, capture in zip(args.client_traces, captures[1:3]):
                context = f"client trace {capture['sequence']}"
                try:
                    trace, _ = read(path)
                except (ValueError, OSError, RecursionError):
                    raise ValueError(f"{context}: could not read trace JSON") from None
                try:
                    verify_client_trace(trace, capture, manifest)
                except Divergence as error:
                    raise Divergence(f"{context}: {error}") from error
                except ValueError as error:
                    raise ValueError(f"{context}: {error}") from error
    except Divergence as error:
        print(f"Diverged at {error}")
        return 1
    except (ValueError, OSError, RecursionError) as error:
        print(f"Invalid evidence: {error}")
        return 2
    scope = "direct save positions checked" if args.saves else "no server saves checked"
    if args.frames:
        scope += ", retained PNG bytes checked"
        if marker_plan is not None:
            scope += ", marker and update rectangle RGB digests checked"
        scope += ", visual equivalence unverified"
    else:
        scope += ", no retained frames checked"
        if not args.saves:
            scope = "record-only, " + scope
    scope += ", resource override and fallback RGB checked" if args.resources else ", no resource frames checked"
    scope += ", client traces checked" if args.client_traces else ", client traces absent"
    print(f"Matched {manifest['evidence']} records ({scope}). "
          "Paired gameplay remains unverified. Independent capture verification required.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
