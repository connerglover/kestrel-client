"""Bind records to retained PNG bytes in a trusted, quiescent local directory.

Only accept noninterlaced 8-bit RGB/RGBA with IHDR, IDAT+ and IEND.
Check framing, CRCs, bounded zlib stream and row filters without interpreting
pixels. No capture provenance, visual comparison or movement evidence.
"""
from hashlib import sha256
import os
import re
import stat
import struct
import zlib

if __package__:
    from . import server_motion
else:
    import server_motion


MAX_BYTES = 64 * 1024 * 1024
MAX_PIXELS = 4096 * 4096
SIGNATURE = b"\x89PNG\r\n\x1a\n"


def check(condition):
    if not condition:
        raise ValueError("invalid retained frame")


def local_file(name):
    check(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]{0,95}\.png", name))
    check(not re.fullmatch(r"(?i)(con|prn|aux|nul|com\d|lpt\d)\.png", name))
    path = server_motion.ROOT
    for part in ("out", "local-189", name):
        path /= part
        info = path.lstat()
        check(not (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT))
        check(stat.S_ISREG(info.st_mode) if part == name else stat.S_ISDIR(info.st_mode))
    check(info.st_nlink == 1 and 0 < info.st_size <= MAX_BYTES)
    return path, info


def read_frame(name):
    path, initial = local_file(name)
    with path.open("rb") as stream:
        server_motion.check_stable(initial, os.fstat(stream.fileno()))
        server_motion.check_stable(initial, local_file(name)[1])
        data = stream.read(initial.st_size + 1)
        check(len(data) == initial.st_size)
        server_motion.check_stable(initial, os.fstat(stream.fileno()))
        server_motion.check_stable(initial, local_file(name)[1])
    return data


def validate_png(data):
    check(len(data) <= MAX_BYTES and data.startswith(SIGNATURE))
    view = memoryview(data)
    offset = len(SIGNATURE)
    compressed = bytearray()
    for index in range(8192):
        check(offset + 12 <= len(data))
        size, kind = struct.unpack_from(">I4s", view, offset)
        end = offset + 8 + size
        check(end + 4 <= len(data))
        check(zlib.crc32(view[offset + 4:end]) == struct.unpack_from(">I", view, end)[0])
        payload = view[offset + 8:end]
        offset = end + 4
        if index == 0:
            check(kind == b"IHDR" and size == 13)
            width, height, depth, color, method, filtering, interlace = struct.unpack(">IIBBBBB", payload)
            check(0 < width <= 8192 and 0 < height <= 8192 and width * height <= MAX_PIXELS)
            check(depth == 8 and color in (2, 6) and method == filtering == interlace == 0)
            stride = 1 + width * (3 if color == 2 else 4)
        elif kind == b"IDAT":
            compressed.extend(payload)
        else:
            check(kind == b"IEND" and size == 0 and offset == len(data) and compressed)
            decoder = zlib.decompressobj()
            expected = stride * height
            rows = decoder.decompress(compressed, expected + 1)
            check(len(rows) == expected and decoder.eof and not decoder.unused_data)
            check(all(value <= 4 for value in rows[::stride]))
            return
    raise ValueError("too many PNG chunks")


def verify_frames(names, captures):
    check(len(names) == 8 and len(captures) == 4)
    if len({name.casefold() for name in names}) != 8:
        raise ValueError("expected separate frame files per capture")
    for index, name in enumerate(names):
        stage = ("before", "after")[index % 2]
        capture = captures[index // 2]
        try:
            data = read_frame(name)
            check(sha256(data).hexdigest() == capture[stage]["frame_sha256"])
            validate_png(data)
            del data
        except (ValueError, OSError, zlib.error):
            raise ValueError(f"capture {index // 2 + 1} {stage}: invalid or inconsistent retained PNG") from None
