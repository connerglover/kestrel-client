"""Generate synthetic render-pack inputs and expected identities entirely offline."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import zipfile
import zlib


COLORS = {
    "base_stone": [134, 74, 216],
    "base_dirt": [245, 187, 31],
    "a_stone": [235, 54, 69],
    "a_dirt": [38, 191, 108],
    "b_stone": [44, 109, 232],
    "b_dirt": [245, 102, 22],
}
STONE = "assets/minecraft/textures/blocks/stone.png"
DIRT = "assets/minecraft/textures/blocks/dirt.png"


def png(pattern, side=16):
    """An opaque RGBA swatch with filter type zero on every row."""
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    header = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    row = b"\0" + bytes([*COLORS[pattern], 255]) * side
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(row * side, level=0)) + chunk(b"IEND", b""))


def json_bytes(data):
    return (json.dumps(data, indent=2) + "\n").encode("utf-8")


def pack(name):
    return {
        "pack.mcmeta": json_bytes({"pack": {
            "pack_format": 1, "description": f"Kestrel synthetic swatches {name}"
        }}),
        STONE: png(name.lower() + "_stone"),
        DIRT: png(name.lower() + "_dirt"),
    }


def step(stone, dirt, *packs):
    # A complete selection in descending priority. The base is always implicit.
    return {"packs": ["packs/" + p for p in packs], "stone_id": stone, "dirt_id": dirt}


def manifest():
    # Keep expectations explicit, independent of any pack lookup implementation.
    base = step("base_stone", "base_dirt")
    single = step("a_stone", "a_dirt", "A")
    cases = {
        "base": [base],
        "single": [single],
        "zip": [step("a_stone", "a_dirt", "A.zip")],
        "precedence": [step("a_stone", "a_dirt", "A", "B")],
        "reverse": [step("b_stone", "b_dirt", "B", "A")],
        "partial": [step("a_stone", "b_dirt", "A-partial", "B")],
        "default-fallback": [step("a_stone", "base_dirt", "A-partial")],
        "disable": [single, base],
        "resolution": [single, step("a_stone", "a_dirt", "A-32")],
        "repeat": [single] * 3,
    }
    return {
        "cases": [{"id": "render-pack/" + key, "steps": steps} for key, steps in cases.items()],
        "base": "base",
        "colors": COLORS,
    }


def generate(root):
    root.mkdir(parents=True, exist_ok=False)
    a = pack("A")
    folders = {
        "base": {STONE: png("base_stone"), DIRT: png("base_dirt")},
        "packs/A": a,
        "packs/B": pack("B"),
        "packs/A-partial": {key: data for key, data in a.items() if key != DIRT},
        "packs/A-32": {**a, STONE: png("a_stone", 32)},
    }
    paths = ["packs/A.zip", "manifest.json"]
    for folder, files in folders.items():
        for name, data in files.items():
            path = f"{folder}/{name}"
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).write_bytes(data)
            paths.append(path)

    with zipfile.ZipFile(root / "packs/A.zip", "x") as archive:
        for name, data in a.items():
            entry = zipfile.ZipInfo(name, (2000, 1, 1, 0, 0, 0))
            entry.create_system = 3  # Fixed Unix metadata on all platforms.
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, data, compress_type=zipfile.ZIP_STORED)

    (root / "manifest.json").write_bytes(json_bytes(manifest()))
    hashes = "".join(
        f"{hashlib.sha256((root / path).read_bytes()).hexdigest()}  {path}\n"
        for path in sorted(paths)
    )
    (root / "SHA256SUMS").write_bytes(hashes.encode("ascii"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="a new directory, e.g. out/pack-fixture")
    args = parser.parse_args()
    try:
        generate(args.output)
    except FileExistsError:
        parser.error(f"refusing to overwrite existing path {args.output}")
    except OSError as error:
        parser.error(str(error))
