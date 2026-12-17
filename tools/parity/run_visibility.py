"""Compare the GPU marker masks against an independent geometric prediction."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import uuid

import compare
from run_view import ROOT, save
from visibility_oracle import WIDTH, HEIGHT, expected

BINARY = ROOT / "target/debug/examples" / ("observe_visibility.exe" if os.name == "nt" else "observe_visibility")


def measure(slug, masks):
    compare.require(len(masks) == 10, "expected combined mask plus nine isolated masks")
    combined, *isolated = masks
    for mask in masks:
        compare.require(isinstance(mask, list) and all(
            type(pixel) is int and 0 <= pixel < WIDTH * HEIGHT for pixel in mask
        ) and sorted(set(mask)) == mask, "invalid framebuffer mask")
    compare.require(sorted(p for row in isolated for p in row) == combined,
                    "isolated marker masks overlap or differ from combined frame")
    predicted = expected(slug, raster=True)
    ids, bounds = [], {}
    for marker, pixels in enumerate(isolated, 1):
        delta = set(pixels) ^ predicted[marker]
        compare.require(not delta, f"{slug} marker {marker} differs at {len(delta)} pixels {sorted(delta)[:8]}")
        if pixels:
            xs = [p % WIDTH for p in pixels]
            ids.append(marker)
            bounds[str(marker)] = [min(xs), pixels[0] // WIDTH, max(xs), pixels[-1] // WIDTH]
    return dict(visible_ids=ids, pixel_bounds=bounds)


def run(output):
    output.mkdir(parents=True, exist_ok=False)
    build = hashlib.sha256(BINARY.read_bytes()).hexdigest()
    total = 0
    for key, test in compare.catalog().items():
        if not key.startswith("render-visibility/"):
            continue
        slug = key.split("/")[1]
        settings = dict(id=key, spec_sha256=test["spec_sha256"], schema="visibility-v1",
                        size=[WIDTH, HEIGHT], fov_y_deg=70, eye=[0, 65, 0], forward="+Z", right="-X",
                        near=0.1, far=64, samples=1, bobbing=False, overlays=False,
                        units="integer centers, sixteen subcells per axis, one unit per box",
                        markers="solid distinct colors, 1..9 by increasing y then x",
                        wall="x and relative y from -4 through 4, one unit thick, center z=6",
                        rails="x across three columns, depth 2/16 centered, heights 6..9 and 12..15 sixteenths",
                        posts="centered 4/16 square, full height",
                        transmission="glass alpha 52/255, water 112/255 between glass at z=5 and z=7",
                        sample="settled RGBA8 vs same wall without markers, attribute by isolated rerender",
                        pixel_bounds="string marker ID to [left, top, right, bottom], inclusive, zero-based")
        checksum = save(output / (slug + ".input.json"), settings)
        result = subprocess.run([BINARY, slug], capture_output=True, text=True, timeout=60)
        compare.require(result.returncode == 0, f"{key} observer failed: {result.stderr[-350:]}")
        masks = [json.loads(line) for line in result.stdout.splitlines()]
        rays = expected(slug)
        differences = {str(i): sorted(set(masks[i]) ^ pixels) for i, pixels in rays.items()}
        save(output / (slug + ".pixels.json"), dict(adapter=result.stderr.strip(), masks=masks,
                                                  closed_ray_differences=differences))
        values = measure(slug, masks)
        record = dict(id=key, role="kestrel", target=test["target"], build_sha256=build,
                      run_id=uuid.uuid4().hex, spec_sha256=test["spec_sha256"],
                      input_sha256=checksum, complete=True,
                      values={field: values[field] for field in test["fields"]})
        compare.observation(record, "kestrel", test)
        save(output / (slug + ".kestrel.json"), record)
        total += len(masks[0])
        print(key, values["visible_ids"], len(masks[0]), "pixels")
    compare.require(build == hashlib.sha256(BINARY.read_bytes()).hexdigest(), "Observer changed during capture")
    print(f"Kestrel only, {total} marker pixels. No vanilla pair.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New local result directory")
    try:
        run(parser.parse_args().output)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
