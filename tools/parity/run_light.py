"""Check the Kestrel light volume against analytic paths in synthetic rooms."""
import argparse
import hashlib
from itertools import product
import os
from pathlib import Path
import subprocess
import uuid

import compare
from run_view import ROOT, save

BINARY = ROOT / "target/debug/examples" / ("observe_light.exe" if os.name == "nt" else "observe_light")
AXIS = range(-8, 9)
CELLS = [(x, y, z) for z, y, x in product(AXIS, repeat=3)]
DIRECTIONS = [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)]
SAMPLES = [(0, 0, 0)] + [tuple(d * v for v in axis) for axis in DIRECTIONS for d in range(1, 9)]
PHASES = {
    "sealed": ["sealed"], "torch": ["torch"], "remove": ["torch", "remove"],
    "glow": ["glow"], "two": ["two"], "occlude": ["occlude"],
    "opening": ["opening"], "glass": ["glass"], "water": ["water"],
    "reseal": ["no-roof", "sealed"],
}


def room(phase):
    """One character per cell. The outermost layer belongs to the shell."""
    cells = {p: "." for p in CELLS}
    for a, b in product(AXIS, repeat=2):
        cells[a, -8, b] = cells[a, 8, b] = "#"
        cells[-8, a, b] = cells[8, a, b] = "#"
        cells[a, b, -8] = cells[a, b, 8] = "#"
    if phase in ("torch", "remove"):
        cells[0, -1, 0] = "#"
        if phase == "torch":
            cells[0, 0, 0] = "T"
    elif phase in ("glow", "occlude"):
        cells[0, 0, 0] = "L"
        if phase == "occlude":
            for y, z in product(AXIS, repeat=2):
                cells[2, y, z] = "#"
    elif phase == "two":
        cells[-4, 0, 0] = cells[4, 0, 0] = "L"
    elif phase == "no-roof":
        for x, z in product(AXIS, repeat=2):
            cells[x, 8, z] = "."
    elif phase in ("opening", "glass", "water"):
        cells[0, 8, 0] = "G" if phase == "glass" else "."
        if phase == "water":
            cells[0, 1, 0] = "G"
            for y in range(2, 8):
                cells[0, y, 0] = "W"
                cells[0, y, -1] = cells[0, y, 1] = "G"
                cells[-1, y, 0] = cells[1, y, 0] = "G"
    else:
        compare.require(phase == "sealed", "unknown room phase")
    return "".join(cells.values())


def expected(phase, x, y, z):
    """Closed-form block, sky and occupancy values without a propagation solver."""
    lateral = abs(x) + abs(z)
    distance = lateral + abs(y)
    if y == 8 and phase == "no-roof":
        return 0, 15, False
    if (x, y, z) == (0, 8, 0) and phase in ("opening", "glass", "water"):
        return 0, 15, phase == "glass"
    if max(abs(x), abs(y), abs(z)) == 8:
        return 0, 0, True
    if phase in ("torch", "remove"):
        if (x, y, z) == (0, -1, 0):
            return 0, 0, True
        if phase == "torch":
            # Below the support the shortest path must step out and back.
            detour = 2 if lateral == 0 and y < -1 else 0
            return max(0, 14 - distance - detour), 0, distance == 0
    if phase == "occlude" and x >= 2:
        return 0, 0, x == 2
    if phase in ("glow", "occlude"):
        return max(0, 15 - distance), 0, distance == 0
    if phase == "two":
        nearest = abs(abs(x) - 4) + abs(y) + abs(z)
        return max(0, 15 - nearest), 0, nearest == 0
    if phase == "no-roof":
        return 0, 15, False
    if phase in ("opening", "glass"):
        return 0, 15 - lateral, False
    if phase == "water":
        # The top water cell transmits 12. Light can leave the column there
        # and descend outside it, then re-enter through water or the base.
        outside = 12 - 1 - (7 - y)
        if lateral:
            return 0, max(0, outside - (lateral - 1)), lateral == 1 and y >= 2
        if y >= 2:
            return 0, max(15 - 3 * (8 - y), outside - 3), True
        return 0, max(0, outside - 1), y == 1
    compare.require(phase in ("sealed", "remove"), "unknown expected phase")
    return 0, 0, False


def measure(slug, raw):
    phases = PHASES[slug]
    compare.require(len(raw) == 3 * len(CELLS) * len(phases), f"{slug}: wrong sample count")
    final = {}
    offset = 0
    for phase in phases:
        for p in CELLS:
            actual = tuple(raw[offset:offset + 3])
            offset += 3
            predicted = expected(phase, *p)
            compare.require(actual == predicted,
                            f"{slug}/{phase} at {p}: measured {actual}, expected {predicted}")
            final[p] = actual
    return dict(block_light=[final[p][0] for p in SAMPLES],
                sky_light=[final[p][1] for p in SAMPLES],
                occupied=[bool(final[p][2]) for p in SAMPLES])


def run(output):
    cases = {k.split("/")[1]: v for k, v in compare.catalog().items() if k.startswith("render-light/")}
    compare.require(cases.keys() == PHASES.keys(), "lighting catalog and fixtures differ")
    build = hashlib.sha256(BINARY.read_bytes()).hexdigest()
    output.mkdir(parents=True, exist_ok=False)
    total = 0
    for slug, test in cases.items():
        maps = [room(phase) for phase in PHASES[slug]]
        settings = dict(id=test["id"], spec_sha256=test["spec_sha256"], schema="room-light-v1",
                        center=[0, 80, 0], size=[17, 17, 17], east="+X", up="+Y",
                        layout="relative xyz from -8 to +8, x fastest then y then z",
                        materials={".": "air", "#": "stone", "G": "glass",
                                   "W": "water", "T": "torch", "L": "glow"},
                        opacity={"#": 15, "L": 15, "W": 3, "default": 0},
                        emission={"T": 14, "L": 15, "default": 0},
                        sky="15 from above only", weather=False, ticks=0,
                        phases=PHASES[slug], maps=maps,
                        sample="solve each map in the same volume, report last map only",
                        offsets=SAMPLES, occupied="any non-air cell",
                        raw="block, sky, occupied (0 or 1) bytes per cell in map order for each phase")
        checksum = save(output / (slug + ".input.json"), settings)
        result = subprocess.run([BINARY], input="".join(maps).encode("ascii"),
                                capture_output=True, timeout=30)
        compare.require(result.returncode == 0, f"{slug} observer failed: {result.stderr[-350:]}")
        with (output / (slug + ".cells.bin")).open("xb") as f:
            f.write(result.stdout)
        values = measure(slug, result.stdout)
        record = dict(id=test["id"], role="kestrel", target=test["target"], build_sha256=build,
                      run_id=uuid.uuid4().hex, spec_sha256=test["spec_sha256"],
                      input_sha256=checksum, complete=True, values=values)
        compare.observation(record, "kestrel", test)
        save(output / (slug + ".kestrel.json"), record)
        total += len(result.stdout) // 3
        print(test["id"], len(maps), "settled map(s),", len(SAMPLES), "reported samples")
    compare.require(build == hashlib.sha256(BINARY.read_bytes()).hexdigest(), "Observer changed during capture")
    print(f"Kestrel only, {total} cell triples checked. No vanilla pair.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New local result directory")
    try:
        run(parser.parse_args().output)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
