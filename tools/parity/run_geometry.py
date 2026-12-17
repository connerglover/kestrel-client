"""Compare settled five-view GPU silhouettes with independently projected author boxes."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import uuid
import zlib

import compare
from geometry_oracle import SIZE, expected
from run_seams import ROOT, write_json

BINARY = ROOT / "target/debug/examples" / ("observe_geometry.exe" if os.name == "nt" else "observe_geometry")
FACES = ["-X", "+X", "-Z", "+Z", "+Y"]
STRIDE = SIZE * SIZE * 4

# Synthetic drawings, not a model or connection ruleset from a game.
# Coordinates use the lower corner of the central region as the origin.
FLOOR = [2, -16, -1, -16, 32, 0, 32]
LOW = [1, 0, 0, 0, 16, 8, 16]
HIGH = [1, 0, 8, 0, 16, 16, 16]
POST = [1, 6, 0, 6, 10, 16, 10]
RAIL = [POST, [1, 0, 6, 7, 16, 9, 9], [1, 0, 12, 7, 16, 15, 9]]
CROSS = [[1, 0, 0, 7, 16, 16, 9], [1, 7, 0, 0, 9, 16, 16]]
SHAPES = {
    "slab-low": [[LOW]],
    "slab-high": [[HIGH]],
    "double": [[LOW, HIGH]],
    "stairs": [[LOW, [1, 8, 8, 0, 16, 16, 16]]],
    "inverted": [[HIGH, [1, 8, 0, 0, 16, 8, 16]]],
    "fence-post": [[POST]],
    "fence-line": [RAIL + [[2, x0+d, y0, z0, x1+d, y1, z1]
                           for d in (-16, 16) for _, x0, y0, z0, x1, y1, z1 in RAIL]],
    "pane-cross": [CROSS + [[2, -16, 0, 7, 0, 16, 9], [2, 16, 0, 7, 32, 16, 9],
                             [2, 7, 0, -16, 9, 16, 0], [2, 7, 0, 16, 9, 16, 32]]],
    "trapdoor": [[[1, 0, 0, 0, 16, 3, 16]], [[1, 0, 0, 0, 16, 16, 3]]],
    "snow": [[[1, 0, 0, 0, 16, height, 16]] for height in range(2, 16, 2)],
}


def manifest(case, phases):
    return dict(id=case["id"], spec_sha256=case["spec_sha256"], schema="solid-box-mask-v1",
                origin=[0, 70, 0], units_per_region=16,
                boxes="material x0 y0 z0 x1 y1 z1 relative to origin, upper limits exclusive",
                materials={"1": [255, 255, 255, 255], "2": [128, 32, 32, 255]},
                stages=[[FLOOR, *boxes] for boxes in phases],
                camera=dict(center=[8, 8, 8], distance=64, faces=FACES, above_up="-Z",
                            fov_y_degrees=60, near=0.1, far=256, size=[SIZE, SIZE]),
                timeline="Replace all boxes, settle the mesh queue, capture all five directions.",
                mask="One digest per stage. Canonical JSON of five arrays of top-first rows "
                     "with 1 for visible white and 0 for background or occluder.")


def mask(frame):
    compare.require(len(frame) == STRIDE, "Truncated readback")
    palette = {}
    support = background = False
    for pixel in set(zip(*[iter(frame)] * 4)):
        r, g, b, a = pixel
        compare.require(a == 255, "Unexpected transparency")
        if r == g == b and r > 100:
            palette[pixel] = "1"
        elif r > g == b and r <= 128:
            support = True
            palette[pixel] = "0"
        elif r < g < b:
            background = True
            palette[pixel] = "0"
        else:
            raise ValueError(f"Unclassified pixel {pixel}")
    compare.require(support and background, "Missing supporting plane or backdrop")
    digits = "".join(palette[p] for p in zip(*[iter(frame)] * 4))
    return [digits[i:i+SIZE] for i in range(0, len(digits), SIZE)]


def run(output):
    catalog = compare.catalog()
    cases = {k.split("/")[1]: v for k, v in catalog.items() if k.startswith("render-geometry/")}
    compare.require(list(cases) == list(SHAPES), "Geometry catalog changed")
    with BINARY.open("rb") as file:
        build = hashlib.file_digest(file, "sha256").hexdigest()
    output.mkdir(parents=True, exist_ok=False)
    jobs = {key: manifest(case, SHAPES[key]) for key, case in cases.items()}
    inputs = {key: write_json(output / (key+".input.json"), job) for key, job in jobs.items()}
    lines = [" ".join(str(n) for box in boxes for n in box)
             for job in jobs.values() for boxes in job["stages"]]
    request = ("\n".join(lines) + "\n").encode("ascii")
    proc = subprocess.run([BINARY], input=request, capture_output=True, timeout=300)
    (output / "adapter.log").write_bytes(proc.stderr)
    (output / "frames.rgba8.zlib").write_bytes(zlib.compress(proc.stdout))
    compare.require(proc.returncode == 0, proc.stderr.decode(errors="replace")[-1000:])
    compare.require(len(proc.stdout) == len(lines)*len(FACES)*STRIDE, "Incomplete frame stream")
    offset = visible = 0
    records = {}
    for key, case in cases.items():
        hashes = []
        for index, boxes in enumerate(jobs[key]["stages"]):
            views = []
            for face in FACES:
                actual = mask(proc.stdout[offset:offset+STRIDE])
                offset += STRIDE
                oracle = expected(boxes, face)
                if actual != oracle:
                    y = next(i for i in range(SIZE) if actual[i] != oracle[i])
                    x = next(i for i in range(SIZE) if actual[y][i] != oracle[y][i])
                    raise ValueError(f"{key} step {index+1} {face} at {x},{y}: "
                                     f"expected {oracle[y][x]}, observed {actual[y][x]}")
                visible += sum(row.count("1") for row in actual)
                views.append(actual)
            hashes.append(compare.digest(views))
        compare.require(len(set(hashes)) == len(hashes), f"{key} unchanged across steps")
        values = ({"layer_masks": hashes} if key == "snow"
                  else dict(zip(case["fields"], hashes, strict=True)))
        record = dict(id=case["id"], role="kestrel", target=case["target"], build_sha256=build,
                      spec_sha256=case["spec_sha256"], input_sha256=inputs[key],
                      run_id=uuid.uuid4().hex, complete=True, values=values)
        compare.observation(record, "kestrel", case)
        records[key] = record
    for key, record in records.items():
        write_json(output / (key+".kestrel.json"), record)
    print(f"Kestrel: {len(cases)} cases, {offset // STRIDE} exact GPU masks, {visible:,} target pixels.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="Fresh local output directory")
    try:
        run(parser.parse_args().output)
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        parser.error(str(exc))
