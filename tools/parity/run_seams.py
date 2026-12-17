"""Check ten settled GPU seam cases using original, independently projected fixtures."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import uuid
import zlib

import compare
from pack_fixture import json_bytes

ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / "target/debug/examples" / ("observe_seams.exe" if os.name == "nt" else "observe_seams")
SIZE = 128
CORNERS = {
    "interior": [7, 71, 7], "positive-x": [15, 71, 7], "negative-x": [-17, 71, 7],
    "positive-z": [7, 71, 15], "negative-z": [7, 71, -17], "zero-corner": [-1, 71, -1],
    "section": [7, 79, 7], "triple": [15, 79, 15], "lower": [15, 0, 15],
    "upper": [15, 254, 15],
}
FACES = ["-X", "+X", "-Y", "+Y", "-Z", "+Z"]
# Right and up use the camera's positive screen axes. Below/above use zero yaw.
# Removing the minimum corner along the transverse axes affects these quadrants.
CUT_LEFT = [True, False, True, True, False, True]
CUT_TOP = [False, False, False, True, False, False]


def write_json(path, value):
    payload = json_bytes(value)
    with path.open("xb") as file:
        file.write(payload)
    return hashlib.sha256(payload).hexdigest()


def manifest(test, origin):
    cx, _, cz = [n // 16 for n in origin]
    cells = [[origin[0] + x, origin[1] + y, origin[2] + z]
             for x in range(2) for y in range(2) for z in range(2)]
    views = []
    for side, face in enumerate(FACES):
        axis = side // 2
        eye = [n + 1 for n in origin]
        eye[axis] += 5 if side % 2 else -5
        cut = origin.copy()
        cut[axis] += side % 2
        views.append(dict(face=face, eye=eye, remove=cut,
                          yaw_degrees=[90, -90, 0, 0, 180, 0][side],
                          pitch_degrees=[0, 0, 90, -90, 0, 0][side]))
    return dict(id=test["id"], spec_sha256=test["spec_sha256"], schema="axial-stone-mask-v1",
                chunk_columns=[[x, z] for x in range(cx-1, cx+2) for z in range(cz-1, cz+2)],
                section_y=list(range(16)), load_order="column order then ascending section Y",
                initial="air", ordered_solid_cells=cells, material="opaque white",
                clear_linear_rgb=[0.018, 0.032, 0.057], views=views, fov_y_degrees=90,
                camera_convention="zero toward -Z, positive yaw right, positive pitch up",
                near=0.1, far=32, viewport=[SIZE, SIZE], single_sample=True,
                lower_view="include all six, axial observer accessible outside build volume",
                timeline="settle/read, remove/settle/read, restore before next side",
                settle="all submitted section meshes installed; read completed framebuffer",
                masks="1 for visible opaque target, 0 for uniform background; top-to-bottom rows "
                      "of ASCII digits in left-to-right order. Hash canonical JSON of six masks in view order.")


def extract(frame):
    backdrop = frame[:4]
    compare.require(backdrop[0] < backdrop[1] < backdrop[2] and backdrop[3] == 255,
                    "expected the solid blue-gray backdrop")
    mask = []
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            i = 4 * (y * SIZE + x)
            pixel = frame[i:i+4]
            if pixel == backdrop:
                row.append("0")
            elif pixel[0] == pixel[1] == pixel[2] and pixel[0] > 100 and pixel[3] == 255:
                row.append("1")
            else:
                raise ValueError(f"unclassified pixel at {(x,y)}: {list(pixel)}")
        mask.append("".join(row))
    return mask


def expected(side, after):
    # At 90 deg, front depth 4 projects one unit to 64/4=16 pixels.
    # In the removed quadrant the exposed layer is at depth 5, so 64/5=12.8
    # pixel centers cover 13 columns and rows adjacent to the center.
    mask = []
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            in_cut = (x < 64) == CUT_LEFT[side] and (y < 64) == CUT_TOP[side]
            radius = 13 if after and in_cut else 16
            row.append("1" if 64-radius <= x < 64+radius and 64-radius <= y < 64+radius else "0")
        mask.append("".join(row))
    return mask


def run(output):
    tests = compare.catalog()
    keys = [k for k in tests if k.startswith("render-seams/")]
    compare.require(keys == ["render-seams/" + s for s in CORNERS], "Seam case catalog changed")
    with BINARY.open("rb") as file:
        build = hashlib.file_digest(file, "sha256").hexdigest()
    output.mkdir(parents=True, exist_ok=False)
    inputs = {}
    for key in keys:
        slug = key.split("/")[1]
        inputs[slug] = write_json(output / (slug+".input.json"), manifest(tests[key], CORNERS[slug]))
    request = "".join(" ".join(map(str, corner)) + "\n" for corner in CORNERS.values())
    run = subprocess.run([BINARY], input=request.encode(), capture_output=True, timeout=300)
    (output / "adapter.log").write_bytes(run.stderr)
    # Retain every raw pixel, including a partial output on observer failure.
    (output / "frames.rgba8.zlib").write_bytes(zlib.compress(run.stdout))
    compare.require(run.returncode == 0, run.stderr.decode(errors="replace")[-1000:])
    stride = SIZE * SIZE * 4
    compare.require(len(run.stdout) == len(keys)*12*stride, "Incomplete frame stream")
    observations = []
    for case, key in enumerate(keys):
        slug = key.split("/")[1]
        phases = [[], []]
        for side, face in enumerate(FACES):
            for phase in range(2):
                i = (case*12 + side*2 + phase)*stride
                mask = extract(run.stdout[i:i+stride])
                oracle = expected(side, phase)
                if mask != oracle:
                    y = next(y for y in range(SIZE) if mask[y] != oracle[y])
                    x = next(x for x in range(SIZE) if mask[y][x] != oracle[y][x])
                    raise ValueError(f"{key} {face} phase {phase} at {(x,y)}: "
                                     f"expected {oracle[y][x]}, observed {mask[y][x]}")
                phases[phase].append(mask)
        values = dict(before_mask_sha256=compare.digest(phases[0]), after_mask_sha256=compare.digest(phases[1]))
        record = dict(id=key, role="kestrel", target=tests[key]["target"], build_sha256=build,
                      spec_sha256=tests[key]["spec_sha256"], input_sha256=inputs[slug],
                      run_id=uuid.uuid4().hex, complete=True, values=values)
        compare.observation(record, "kestrel", tests[key])
        observations.append((slug, record))
    for slug, record in observations:
        write_json(output / (slug+".kestrel.json"), record)
    print(f"Kestrel: {len(keys)} cases, 120 settled GPU masks. All match analytic projections.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Fresh local output directory")
    try:
        run(parser.parse_args().output)
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
