"""Measure Kestrel's offscreen camera with synthetic white markers."""
import argparse
import cmath
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import uuid

import compare
from pack_fixture import json_bytes

ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / "target/debug/examples" / ("observe_view.exe" if os.name == "nt" else "observe_view")
MARKERS = {"center": [0, 70, 8], "left": [2, 70, 8], "right": [-2, 70, 8],
           "up": [0, 72, 8], "down": [0, 68, 8]}
# Width, height, vertical FOV, degrees right from south, degrees down.
VIEWS = {
    "baseline": [1280, 720, 70, 0, 0],
    "wide": [1920, 800, 70, 0, 0],
    "square": [720, 720, 70, 0, 0],
    "odd": [851, 479, 70, 0, 0],
    "narrow": [1280, 720, 30, 0, 0],
    "wide-angle": [1280, 720, 110, 0, 0],
    "left-fringe": [1280, 720, 70, -40, 0],
    "right-fringe": [1280, 720, 70, 40, 0],
    "downward": [1280, 720, 70, 0, 32],
    "rear": [1280, 720, 70, 180, 0],
}


def project(view, position):
    """Independent double-precision pinhole model in world units."""
    width, height, fov, right, down = view
    x, y, z = position
    # Facing south, screen right is west. Rotate horizontally, then vertically.
    horizontal = complex(z, -x) * cmath.rect(1, -math.radians(right))
    vertical = complex(horizontal.real, y - 70) * cmath.rect(1, math.radians(down))
    if not 0.1 <= vertical.real <= 64:
        return None
    scale = height / (2 * math.tan(math.radians(fov / 2)) * vertical.real)
    u, v = width / 2 + horizontal.imag * scale, height / 2 - vertical.imag * scale
    return [u, v] if 0 <= u < width and 0 <= v < height else None


def measure(view, masks):
    width, height = view[:2]
    frame, *isolated = masks
    compare.require(len(isolated) == len(MARKERS), "wrong marker count")
    for mask in masks:
        compare.require(isinstance(mask, list) and all(
            type(i) is int and 0 <= i < width * height for i in mask
        ) and sorted(set(mask)) == mask, "invalid pixel mask")
    compare.require(sorted(i for mask in isolated for i in mask) == frame,
                    "isolated masks differ from the first frame or overlap")
    centers, visible = [], []
    for (name, position), mask in zip(MARKERS.items(), isolated):
        predicted = project(view, position)
        compare.require(bool(mask) == (predicted is not None), f"{name} visibility differs")
        if not mask:
            centers.append(None)
            continue
        visible.append(name)
        xs, ys = [i % width for i in mask], [i // width for i in mask]
        center = [(min(axis) + max(axis) + 1) // 2 for axis in (xs, ys)]
        # One pixel allows for coverage quantization, integer tie breaking
        # and subpixel perspective skew. Never adjust the measured values.
        compare.require(max(abs(a - b) for a, b in zip(center, predicted)) <= 1,
                        f"{name} center {center} differs from projection {predicted}")
        centers.append(center)
    return dict(marker_pixels=centers, visible_markers=sorted(visible))


def digest_binary():
    digest = hashlib.sha256()
    with BINARY.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def save(path, data):
    payload = json_bytes(data)
    with path.open("xb") as file:
        file.write(payload)
    return hashlib.sha256(payload).hexdigest()


def run(output):
    catalog = compare.catalog()
    cases = [key for key in catalog if key.startswith("render-view/")]
    compare.require(cases == ["render-view/" + slug for slug in VIEWS],
                    "View catalog and fixtures differ")
    build = digest_binary()
    output.mkdir(parents=True, exist_ok=False)
    baseline = None
    count = 0
    for key in cases:
        test = catalog[key]
        slug = key.split("/")[1]
        view = VIEWS[slug]
        inputs = dict(id=key, spec_sha256=test["spec_sha256"], schema="view-white-v1",
                      eye=[0, 70, 0], south="+Z", near=0.1, far=64,
                      fields=["width", "height", "fov_y_deg", "right_deg", "down_deg"],
                      initial=VIEWS["baseline"], final=view, bobbing=False,
                      marker_order=list(MARKERS), centers=MARKERS,
                      geometry="unlit white XY squares, side 1/8, single sample",
                      sample="first complete final frame, no ticks, no overlays",
                      center="zero-based top left, midpoint of inclusive bounds rounded half up",
                      clipped=None, visible_markers="sorted IDs")
        checksum = save(output / (slug + ".input.json"), inputs)
        result = subprocess.run([BINARY, *map(str, view)], capture_output=True, text=True, timeout=60)
        if result.returncode:
            raise RuntimeError(f"{key}: {result.stderr[-300:]}")
        initial, frame, *isolated = [json.loads(line) for line in result.stdout.splitlines()]
        save(output / (slug + ".pixels.json"),
             dict(adapter=result.stderr.strip(), format="white pixel indices y*width+x",
                  initial=initial, frame=frame, isolated=isolated))
        if slug == "baseline":
            baseline = frame
        compare.require(initial == baseline, f"{key}: initial mask differs from baseline")
        measured = measure(view, [frame, *isolated])
        record = dict(id=key, role="kestrel", target=test["target"], build_sha256=build,
                      run_id=uuid.uuid4().hex, spec_sha256=test["spec_sha256"],
                      input_sha256=checksum, complete=True,
                      values={field: measured[field] for field in test["fields"]})
        compare.observation(record, "kestrel", test)
        save(output / (slug + ".kestrel.json"), record)
        count += len(measured["visible_markers"])
        print(key, measured["marker_pixels"])
    compare.require(build == digest_binary(), "Observer changed during capture. Discard this run.")
    print(f"Kestrel only: {len(cases)} cases, {count} visible markers. No vanilla pair.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New local fixture and result directory")
    output = parser.parse_args().output
    try:
        run(output)
    except FileExistsError:
        parser.error(f"refusing to overwrite existing path {output}")
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
