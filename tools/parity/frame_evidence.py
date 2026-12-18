"""Bind records to retained PNG bytes in a trusted, quiescent local directory.

Only accept noninterlaced 8-bit RGB/RGBA with IHDR, IDAT+ and IEND.
Check framing, CRCs, a bounded zlib stream and reject unchanged visible pixels
in a before/after pair. A marker plan checks the specific RGB rectangles.
Capture origin, visual equivalence and movement require separate evidence.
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
MAX_DIMENSION = 8192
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
            check(0 < width <= MAX_DIMENSION and 0 < height <= MAX_DIMENSION
                  and width * height <= MAX_PIXELS)
            check(depth == 8 and color in (2, 6) and method == filtering == interlace == 0)
            channels = 3 if color == 2 else 4
            stride = 1 + width * channels
        elif kind == b"IDAT":
            compressed.extend(payload)
        else:
            check(kind == b"IEND" and size == 0 and offset == len(data) and compressed)
            decoder = zlib.decompressobj()
            expected = stride * height
            rows = decoder.decompress(compressed, expected + 1)
            check(len(rows) == expected and decoder.eof and not decoder.unused_data)
            check(all(value <= 4 for value in rows[::stride]))
            return width, height, channels, rows
    raise ValueError("too many PNG chunks")


def paeth(left, above, diagonal):
    predicted = left + above - diagonal
    left_error = abs(predicted - left)
    above_error = abs(predicted - above)
    diagonal_error = abs(predicted - diagonal)
    if left_error <= above_error and left_error <= diagonal_error:
        return left
    if above_error <= diagonal_error:
        return above
    return diagonal


def unfilter(row, previous, channels, method):
    if method == 1:
        for column in range(channels, len(row)):
            row[column] = (row[column] + row[column - channels]) & 255
    elif method == 2:
        for column, above in enumerate(previous):
            row[column] = (row[column] + above) & 255
    elif method in (3, 4):
        for column, above in enumerate(previous):
            left = row[column - channels] if column >= channels else 0
            diagonal = previous[column - channels] if column >= channels else 0
            prediction = (left + above) // 2 if method == 3 else paeth(left, above, diagonal)
            row[column] = (row[column] + prediction) & 255


def decoded_rows(image, count):
    width, _, channels, rows = image
    stride = 1 + width * channels
    previous = bytearray(stride - 1)
    for y in range(count):
        offset = stride * y
        row = bytearray(rows[offset + 1:offset + stride])
        unfilter(row, previous, channels, rows[offset])
        yield row
        previous = row


def visible_digest(image):
    """Ignore encoding differences and colors hidden by zero alpha."""
    width, height, channels, _ = image
    digest = sha256(struct.pack(">II", width, height))
    for row in decoded_rows(image, height):
        if channels == 3:
            rgba = bytearray(b"\xff") * (width * 4)
            for channel in range(3):
                rgba[channel::4] = row[channel::3]
        else:
            rgba = row
            if 0 in row[3::4]:
                # Preserve the original row for the next PNG filter.
                rgba = row.copy()
                for offset in range(0, len(row), 4):
                    if not row[offset + 3]:
                        rgba[offset:offset + 3] = b"\0\0\0"
        digest.update(rgba)
    return digest.digest()


def pixel_digests(image, plan):
    width, height, channels, _ = image
    if (width, height) != (plan["width"], plan["height"]):
        raise ValueError("retained PNG dimensions differ from marker plan")
    regions = {}
    for key in ("marker", "update"):
        x, y, w, h = plan[key]
        regions[key] = (x * channels, (x + w) * channels, y, y + h)
    digests = {key: sha256() for key in regions}
    count = max(rectangle[3] for rectangle in regions.values())
    for y, row in enumerate(decoded_rows(image, count)):
        for key, (start, end, top, bottom) in regions.items():
            if top <= y < bottom:
                pixels = row[start:end]
                if channels == 4:
                    if pixels[3::4].count(255) != len(pixels) // 4:
                        raise ValueError(f"{key} rectangle has non-opaque pixels")
                    rgb = bytearray(len(pixels) // 4 * 3)
                    rgb[0::3] = pixels[0::4]
                    rgb[1::3] = pixels[1::4]
                    rgb[2::3] = pixels[2::4]
                    pixels = rgb
                digests[key].update(pixels)
    return {key: digest.hexdigest() for key, digest in digests.items()}


def _verify_frame(name, context, expected_hash, marker_plan, rectangles):
    try:
        data = read_frame(name)
        check(sha256(data).hexdigest() == expected_hash)
        image = validate_png(data)
        del data
    except (ValueError, OSError, zlib.error):
        raise ValueError(f"{context}: invalid or inconsistent retained PNG") from None
    if marker_plan is None:
        return visible_digest(image)
    try:
        actual = pixel_digests(image, marker_plan)
        for rectangle, field, expected in rectangles:
            if actual[rectangle] != expected:
                raise ValueError(f"{rectangle} rectangle RGB digest differs from {field}")
        return actual["update"]
    except ValueError as error:
        raise ValueError(f"{context}: {error}") from None


def verify_frames(names, captures, marker_plan=None):
    check(len(names) == 8 and len(captures) == 4)
    if len({name.casefold() for name in names}) != 8:
        raise ValueError("expected separate frame files per capture")
    for index, name in enumerate(names):
        stage = ("before", "after")[index % 2]
        observed = captures[index // 2][stage]
        context = f"capture {index // 2 + 1} {stage}"
        rectangles = (("marker", "marker", observed["marker"]),
                      ("update", "block", observed["block"])) if marker_plan is not None else ()
        digest = _verify_frame(name, context, observed["frame_sha256"], marker_plan, rectangles)
        if stage == "before":
            before = digest
        elif digest == before:
            raise ValueError(f"{context}: unchanged visible pixels")


def verify_resources(names, captures, marker_plan):
    check(len(names) == 8 and len(captures) == 4 and marker_plan is not None)
    for index, name in enumerate(names):
        stage, field = (("override", "marker"), ("fallback", "fallback"))[index % 2]
        capture = captures[index // 2]
        resource = capture["resource"]
        context = f"capture {index // 2 + 1} resource {stage}"
        rectangles = (("marker", "before.marker", capture["before"]["marker"]),
                      ("update", f"resource.{field}", resource[field]))
        _verify_frame(name, context, resource[f"{stage}_sha256"], marker_plan, rectangles)
