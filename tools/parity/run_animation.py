"""Generate original animation strips and check Kestrel-only GPU observations."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import uuid
import zlib

import compare
from pack_fixture import DIRT, STONE, json_bytes

ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / "target/debug/examples" / ("observe_animation.exe" if os.name == "nt" else "observe_animation")
TICKS = 24
# Include increasing and decreasing channel differences indivisible by four.
COLORS = [[27, 65, 229], [244, 178, 33], [51, 211, 124], [190, 39, 107]]
ANIMATIONS = {
    "default": {},
    "slow": {"frametime": 4},
    "sequence": {"frames": [3, 2, 1, 0]},
    "repeat": {"frames": [0, 0, 2, 2, 1, 1]},
    "partial": {"frametime": 2, "frames": [1, 3]},
    "vary": {"frames": [{"index": i, "time": t} for i, t in enumerate([1, 2, 4, 3])]},
    "one": {"frames": [2]},
    "interpolate": {"frametime": 4, "interpolate": True},
    "restart": {},
    "two-strips": {"frametime": 2},
}

# Independent timeline from the case descriptions. Entry zero is activation.
CYCLES = {
    "default": [0, 1, 2, 3],
    "slow": [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3],
    "sequence": [3, 2, 1, 0],
    "repeat": [0, 0, 2, 2, 1, 1],
    "partial": [1, 1, 3, 3],
    "vary": [0, 1, 1, 2, 2, 2, 2, 3, 3, 3],
    "one": [2],
    "restart": [0, 1, 2, 3],
    "two-strips": [0, 0, 1, 1, 2, 2, 3, 3],
}


def predict(slug, tick):
    if slug == "interpolate":
        index, elapsed = divmod(tick, 4)
        left, right = COLORS[index % 4], COLORS[(index + 1) % 4]
        return [[((4 - elapsed) * a + elapsed * b) // 4 for a, b in zip(left, right)]]
    if slug == "restart" and tick >= 10:
        tick -= 9
    cycle = CYCLES[slug]
    expected = [COLORS[cycle[tick % len(cycle)]]]
    if slug == "two-strips":
        expected.append(COLORS[(tick // 3) % 4])
    return expected


def strip_png():
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    header = struct.pack(">IIBBBBB", 16, 64, 8, 6, 0, 0, 0)
    rows = b"".join((b"\0" + bytes([*rgb, 255]) * 16) * 16 for rgb in COLORS)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(rows, level=0)) + chunk(b"IEND", b""))


def prepare(output, slug, test):
    folder = "packs/" + slug
    files = {"pack.mcmeta": json_bytes({"pack": {
        "pack_format": 1, "description": "Kestrel synthetic animation " + slug
    }})}
    strips = {STONE: ANIMATIONS[slug]}
    if slug == "two-strips":
        strips[DIRT] = {"frametime": 3}
    for path, animation in strips.items():
        files[path] = strip_png()
        files[path + ".mcmeta"] = json_bytes({"animation": animation})
    hashes = {}
    for path, data in files.items():
        target = output / folder / path
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as file:
            file.write(data)
        hashes[path] = hashlib.sha256(data).hexdigest()
    inputs = dict(id=test["id"], spec_sha256=test["spec_sha256"], schema="animation-rgb-v1",
                  pack=folder, files_sha256=hashes, sample_order=list(strips),
                  activation_tick=0, reload_before_ticks=[10] if slug == "restart" else [],
                  sample="unshaded nearest level 0 at (8,8) after each tick",
                  first_tick=1, last_tick=TICKS, format="RGB8 sRGB")
    data = json_bytes(inputs)
    with (output / (slug + ".input.json")).open("xb") as file:
        file.write(data)
    return output / folder, hashlib.sha256(data).hexdigest()


def observe(output, slug, pack):
    args = [BINARY, pack]
    if slug == "two-strips":
        args.append("--two")
    if slug == "restart":
        args.append("--restart")
    result = subprocess.run(args, capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"Observer failed for {slug}: {result.stderr[-300:]}")
    samples = [json.loads(line) for line in result.stdout.splitlines()]
    with (output / (slug + ".pixels.json")).open("xb") as file:
        file.write(json_bytes(dict(samples=samples, adapter=result.stderr.strip())))
    compare.require(len(samples) == TICKS, f"{slug}: expected {TICKS} ticks, got {len(samples)}")
    for tick, sample in enumerate(samples, 1):
        expected = predict(slug, tick)
        # Strict type and length comparison also rules out floats, booleans and extra swatches.
        diff = compare.difference(expected, sample, "samples")
        if diff:
            raise ValueError(f"{slug} tick {tick} {diff}: expected {expected}, got {sample}")
    if slug == "two-strips":
        return dict(stone_rgb_trace=[s[0] for s in samples], dirt_rgb_trace=[s[1] for s in samples])
    return dict(rgb_trace=[s[0] for s in samples])


def run(output):
    tests = compare.catalog()
    keys = [key for key in tests if key.startswith("render-animation/")]
    compare.require(keys == ["render-animation/" + slug for slug in ANIMATIONS],
                    "Animation catalog and fixtures differ")
    build = hashlib.sha256()
    with BINARY.open("rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            build.update(chunk)
    output.mkdir(parents=True, exist_ok=False)
    total = 0
    for key in keys:
        test = tests[key]
        slug = key.split("/")[1]
        pack, checksum = prepare(output, slug, test)
        values = observe(output, slug, pack)
        record = dict(id=key, role="kestrel", target=test["target"], build_sha256=build.hexdigest(),
                      run_id=uuid.uuid4().hex, spec_sha256=test["spec_sha256"],
                      input_sha256=checksum, complete=True, values=values)
        compare.observation(record, "kestrel", test)
        with (output / (slug + ".kestrel.json")).open("xb") as file:
            file.write(json_bytes(record))
        total += len(values) * TICKS
        print(key, TICKS, "ticks")
    print(f"Kestrel only: {len(keys)} cases, {total} RGB samples. No vanilla pair.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New local fixture and result directory")
    output = parser.parse_args().output
    try:
        if output.exists():
            raise FileExistsError
        run(output)
    except FileExistsError:
        parser.error(f"refusing to overwrite existing path {output}")
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired) as error:
        parser.error(str(error))
