"""Synthetic PNG wire fixtures only. No captures or retained user files."""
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


if __name__ == "__main__":
    unittest.main()
