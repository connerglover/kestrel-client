"""Synthetic PNG wire fixtures only. No captures or retained user files."""
from hashlib import sha256
import os
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

import frame_evidence as frames


def chunk(kind, payload):
    body = kind + payload
    return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body))


def png(value=0, *, width=1, height=1, color=2, rows=None, compressed=None):
    header = struct.pack(">IIBBBBB", width, height, 8, color, 0, 0, 0)
    if compressed is None:
        compressed = zlib.compress(rows if rows is not None else bytes([0, value, 0, 0]))
    return (frames.SIGNATURE + chunk(b"IHDR", header) + chunk(b"IDAT", compressed[:2])
            + chunk(b"IDAT", compressed[2:]) + chunk(b"IEND", b""))


class FrameEvidenceTest(unittest.TestCase):
    def test_png_structure(self):
        frames.validate_png(png())
        frames.validate_png(png(height=2, color=6, rows=b"\4abcd\0efgh"))
        good = png()
        stream = zlib.compress(bytes(4))
        for bad in (
            good[1:], good[:-1], good + b"x", good[:-1] + b"x",
            good[:33] + good[8:], good[:33] + good[-12:],
            good[:33] + chunk(b"acTL", bytes(8)) + good[33:],
            png(width=0), png(height=8193), png(width=8192, height=8192), png(color=3),
            png(rows=bytes(3)), png(rows=bytes(5)), png(rows=b"\5abc"),
            png(rows=bytes(1024 * 1024)), png(compressed=stream[:-1]),
            png(compressed=stream * 2), png(compressed=b"bad"),
        ):
            with self.subTest(size=len(bad)), self.assertRaises((ValueError, zlib.error)):
                frames.validate_png(bad)

    def test_rectangles_decode_every_filter_in_rgb_and_rgba(self):
        plan = {"width": 4, "height": 5, "marker": [1, 1, 2, 4], "update": [3, 0, 1, 5]}
        rgb = [
            [bytes((37 + 149 * x + 71 * y + 241 * channel) % 256 for channel in range(3))
             for x in range(4)]
            for y in range(5)
        ]
        expected = {
            "marker": sha256(b"".join(pixel for row in rgb[1:] for pixel in row[1:3])).hexdigest(),
            "update": sha256(b"".join(row[3] for row in rgb)).hexdigest(),
        }
        for channels, color in ((3, 2), (4, 6)):
            for first_filter in range(5):
                with self.subTest(channels=channels, first_filter=first_filter):
                    previous = bytes(4 * channels)
                    filtered = bytearray()
                    for y, pixels in enumerate(rgb):
                        # Transparent pixels outside both rectangles are permitted.
                        row = b"".join(pixel + (bytes([255 if x else 0]) if channels == 4 else b"")
                                       for x, pixel in enumerate(pixels))
                        method = (first_filter + y) % 5
                        filtered.append(method)
                        for index, value in enumerate(row):
                            left = row[index - channels] if index >= channels else 0
                            above = previous[index]
                            corner = previous[index - channels] if index >= channels else 0
                            paeth = min((left, above, corner),
                                        key=lambda item: abs(left + above - corner - item))
                            predict = (0, left, above, (left + above) // 2, paeth)
                            filtered.append((value - predict[method]) % 256)
                        previous = row
                    image = frames.validate_png(
                        png(width=4, height=5, color=color, rows=filtered))
                    self.assertEqual(frames.pixel_digests(image, plan), expected)

    def test_paths_links_size_and_changed_handle(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch("server_motion.ROOT", root))
        folder = root / "out" / "local-189"
        folder.mkdir(parents=True)
        path = folder / "sample.png"
        path.write_bytes(png())
        self.assertEqual(frames.read_frame(path.name), png())
        for name in ("../sample.png", r"..\sample.png", str(path), "x:y.png", "aux.png",
                     "COM1.png", "sample.dat", "sample.png.", "a/b.png"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                frames.read_frame(name)
        with patch.object(frames, "MAX_BYTES", 16), self.assertRaises(ValueError):
            frames.read_frame(path.name)
        other = folder / "other.png"
        other.write_bytes(png())
        with patch.object(os, "fstat", return_value=other.stat()), self.assertRaises(ValueError):
            frames.read_frame(path.name)
        (folder / "alias.png").hardlink_to(path)
        with self.assertRaises(ValueError):
            frames.read_frame(path.name)

    def test_changed_png_bytes_do_not_establish_a_changed_frame(self):
        names = [f"private{i}.png" for i in range(8)]
        first = png(width=2, rows=b"\0abcdef")
        other = png(width=2, rows=b"\0abcdeg")

        def verify(before, after):
            files = [first, other] * 3 + [before, after]
            captures = [
                {stage: {"frame_sha256": sha256(files[index + offset]).hexdigest()}
                 for offset, stage in enumerate(("before", "after"))}
                for index in range(0, 8, 2)
            ]
            with patch.object(frames, "read_frame", side_effect=files):
                frames.verify_frames(names, captures)

        verify(first, other)
        transparent = png(width=2, color=6, rows=b"\0abc\xffdef\0")
        verify(first, transparent)
        # The Up filter still uses hidden color bytes in the preceding row.
        filtered = png(height=2, color=6, rows=b"\0abc\0\2\3\3\3\xff")
        for before, after in (
            (first, png(width=2, rows=b"\1abc\3\3\3")),
            (first, png(width=2, color=6, rows=b"\0abc\xffdef\xff")),
            (transparent, png(width=2, color=6, rows=b"\0abc\xffxyz\0")),
            (filtered, png(height=2, color=6, rows=b"\0xyz\0\0def\xff")),
        ):
            self.assertNotEqual(before, after)
            with self.subTest(after=after), self.assertRaisesRegex(
                    ValueError, r"capture 4 after: unchanged visible pixels"):
                verify(before, after)


if __name__ == "__main__":
    unittest.main()
