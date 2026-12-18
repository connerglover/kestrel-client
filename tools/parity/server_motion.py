"""Offline saved-position comparison for the isolated stock 1.8.9 lane.

python -B tools/parity/server_motion.py before.dat after.dat

Supply two plain filenames under out/local-189, copied from the same player's
server record in a trusted, stable test directory. Use the stopped fixture
before login and a cleanly flushed save after disconnect and before reconnect.
Keep raw copies private. Compare the legacy UUID halves internally only.
Inspect rotation, dimension and ground state for a valid level-lane sample.
Reject death, nonpositive health, riding or sleep evidence at either endpoint.
A nonzero sleep timer excludes the wake transition too. Events between saves
still require independent observation.
Only export coordinates. Merge movement.saved_feet into local_session.py's
corresponding capture. Check baseline_feet against the independently observed
spawn. Displacement is signed XYZ in blocks. Zero travel is valid evidence.
Neither file proves provenance, version, order, flush, inputs or corrections.
Verify these separately. Pass --saves to local_session.py for all four pairs
to check claimed coordinates exactly, baseline and vertical drift within
1/32 block per axis, positive forward travel at save and reconnect relative
to the saved baseline, matching dimension and both
rotations within one degree of the observed spawn facing. When the final save
contains playerGameType, require agreement with the reported spawn mode.

Format references (legacy subset, no general NBT validation)
https://minecraft.wiki/w/NBT_format
https://minecraft.wiki/w/Player.dat_format
https://minecraft.wiki/w/Java_Edition_1.9#NBT_format
https://app.readthedocs.org/projects/nbtparse/downloads/pdf/version-0.7.0/#page=24
https://pkg.go.dev/github.com/VacPlusPlus/go-mc/save#PlayerData
https://wikivg.booky.dev/NBT
https://docs.oracle.com/javase/8/docs/api/java/io/DataInput.html
https://www.minecraftforum.net/forums/minecraft-java-edition/recent-updates-and-snapshots/381926-wip-the-guide-to-summon-commands-1-7-snapshots
"""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import zlib


ROOT = Path(__file__).absolute().parents[2]
MAX_FILE = 1024 * 1024
MAX_RAW = 4 * MAX_FILE
MAX_TAGS = 65536
MAX_DEPTH = 32
REQUIRED = {b"UUIDMost": (4,), b"UUIDLeast": (4,), b"Dimension": (3,), b"OnGround": (1,),
            b"Pos": (9,), b"Rotation": (9,)}
TYPES = {**REQUIRED, b"playerGameType": (3,), b"DeathTime": (2,),
         b"Health": (2, 5), b"HealF": (5,), b"Sleeping": (1,), b"SleepTimer": (2,)}
# One canonical encoding per Java UTF-16 code unit. Without this check an
# overlong alias of a field like Pos would evade the duplicate-name check.
MODIFIED_UTF8 = re.compile(
    rb"(?:[\x01-\x7f]|\xc0\x80|[\xc2-\xdf][\x80-\xbf]"
    rb"|\xe0[\xa0-\xbf][\x80-\xbf]|[\xe1-\xef][\x80-\xbf]{2})*"
)


def check(ok):
    if not ok:
        raise ValueError("invalid snapshot")


class Reader:
    def __init__(self, data):
        self.data = memoryview(data)
        self.offset = 0
        self.remaining = MAX_TAGS

    def take(self, size):
        end = self.offset + size
        check(size >= 0 and end <= len(self.data))
        result = self.data[self.offset:end]
        self.offset = end
        return result

    def unpack(self, fmt):
        return struct.unpack(fmt, self.take(struct.calcsize(fmt)))

    def string(self):
        raw = self.take(self.unpack(">H")[0])
        check(MODIFIED_UTF8.fullmatch(raw))
        return raw

    def charge(self, count):
        check(0 <= count <= self.remaining)
        self.remaining -= count

    def skip(self, kind, depth):
        check(depth <= MAX_DEPTH)
        if 1 <= kind <= 6:
            self.take((1, 2, 4, 8, 4, 8)[kind - 1])
        elif kind in (7, 11):
            self.take(self.unpack(">i")[0] * (1 if kind == 7 else 4))
        elif kind == 8:
            self.string()
        elif kind == 9:
            element, count = self.unpack(">Bi")
            check(element <= 11 and (element or not count))
            self.charge(count)
            for _ in range(count):
                self.skip(element, depth + 1)
        elif kind == 10:
            while (child := self.take(1)[0]):
                self.charge(1)
                self.string()
                self.skip(child, depth + 1)
        else:
            raise ValueError("unsupported tag")

    def player(self):
        check(self.take(1)[0] == 10)
        self.string()
        fields = {}
        while (kind := self.take(1)[0]):
            self.charge(1)
            name = bytes(self.string())
            # A 1.8 mount is a compound on the player. Never inspect its contents.
            check(name != b"Riding")
            if name not in TYPES:
                self.skip(kind, 1)
                continue
            check(name not in fields and kind in TYPES[name])
            if name == b"Pos":
                check(self.unpack(">Bi") == (6, 3))
                fields[name] = self.unpack(">ddd")
            elif name == b"Rotation":
                check(self.unpack(">Bi") == (5, 2))
                fields[name] = self.unpack(">ff")
            else:
                fields[name] = self.unpack({1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f"}[kind])[0]
        check(self.offset == len(self.data) and REQUIRED.keys() <= fields.keys())
        if b"playerGameType" in fields:
            check(fields[b"playerGameType"] in range(4))
        for name in (b"DeathTime", b"Sleeping", b"SleepTimer"):
            check(fields.get(name, 0) == 0)
        for name in (b"Health", b"HealF"):
            if name in fields:
                check(0 < fields[name] < float("inf"))
        check(fields[b"UUIDMost"] or fields[b"UUIDLeast"])
        check(fields[b"Dimension"] in (-1, 0, 1) and fields[b"OnGround"] == 1)
        check(all(abs(value) <= 30_000_000 for value in fields[b"Pos"]))
        yaw, pitch = fields[b"Rotation"]
        check(abs(yaw) <= 360_000 and abs(pitch) <= 90)
        return fields


def local_file(name):
    check(re.fullmatch(r"[A-Za-z0-9_-]{1,96}\.dat", name))
    check(not re.fullmatch(r"(?i)(con|prn|aux|nul|com\d|lpt\d)\.dat", name))
    path = ROOT
    for part in ("out", "local-189", name):
        path /= part
        info = path.lstat()
        check(not (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT))
        check(stat.S_ISREG(info.st_mode) if part == name else stat.S_ISDIR(info.st_mode))
    check(info.st_nlink == 1 and 0 < info.st_size <= MAX_FILE)
    return path, info


def check_stable(initial, current):
    # Windows path and handle metadata may differ for access and creation times.
    check(stat.S_ISREG(current.st_mode) and current.st_nlink == 1)
    check(os.path.samestat(initial, current) and initial.st_ino != 0)
    check(current.st_size == initial.st_size and current.st_mtime_ns == initial.st_mtime_ns)


def snapshot(name):
    path, initial = local_file(name)
    with path.open("rb") as stream:
        check_stable(initial, os.fstat(stream.fileno()))
        check_stable(initial, local_file(name)[1])
        compressed = stream.read(MAX_FILE + 1)
        check(len(compressed) == initial.st_size)
        check_stable(initial, os.fstat(stream.fileno()))
        check_stable(initial, local_file(name)[1])
    decoder = zlib.decompressobj(16 + zlib.MAX_WBITS)
    data = decoder.decompress(compressed, MAX_RAW + 1)
    check(len(data) <= MAX_RAW and decoder.eof and not decoder.unused_data)
    return Reader(data).player(), sha256(data).digest()


def _pair(before, after, *, dimension=None, facing=None, mode=None):
    check(before.casefold() != after.casefold())
    start, baseline = snapshot(before)
    end, _ = snapshot(after)
    for key in (b"UUIDMost", b"UUIDLeast", b"Dimension"):
        check(start[key] == end[key])
    if dimension is not None:
        check(start[b"Dimension"] == dimension)
    if mode is not None and b"playerGameType" in end:
        check(end[b"playerGameType"] == mode)
    if facing is not None:
        for sample in (start, end):
            yaw, pitch = sample[b"Rotation"]
            check(abs((yaw - facing[0] + 180) % 360 - 180) <= 1)
            check(abs(pitch - facing[1]) <= 1)
    first, last = start[b"Pos"], end[b"Pos"]
    return baseline, {"baseline_feet": list(first), "movement": {"saved_feet": list(last)},
            "displacement": [b - a for a, b in zip(first, last)]}


def compare(before, after):
    return _pair(before, after)[1]


def verify_capture(before, after, manifest, capture):
    """Cross-check one validated local_session capture against explicit saves.

    The caller validates the manifest and capture schemas, including cardinal
    facing. No file selection depends on either record. Fail without printing
    raw fields. These two endpoints cannot rule out a mid-run deviation.
    """
    spawn = capture["spawn"]
    fingerprint, result = _pair(before, after, dimension=spawn["dimension"],
                                facing=spawn["facing"], mode=spawn["mode"])
    for baseline, observed in zip(result["baseline_feet"], spawn["feet"], strict=True):
        check(abs(baseline - observed) <= 1 / 32)
    check(result["movement"]["saved_feet"] == capture["movement"]["saved_feet"])
    forward = {"x": 0, "z": 2}[manifest["forward_axis"]]
    delta = result["displacement"]
    check(delta[forward] * manifest["forward_sign"] > 0)
    # A reconnect within tolerance of the save can still be back at the
    # actual starting position when the observed spawn differed slightly.
    restored = capture["reconnect"]["feet"][forward]
    check((restored - result["baseline_feet"][forward]) * manifest["forward_sign"] > 0)
    check(abs(delta[1]) <= 1 / 32)
    # Private equality witness only. Never serialize this player-linked value.
    return fingerprint


def main(argv):
    if len(argv) != 2:
        print("Usage: server_motion.py BEFORE.dat AFTER.dat", file=sys.stderr)
        return 2
    try:
        result = compare(*argv)
    except (ValueError, OSError, zlib.error):
        print("Invalid or incompatible server snapshots.", file=sys.stderr)
        return 2
    print(json.dumps(result, allow_nan=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
