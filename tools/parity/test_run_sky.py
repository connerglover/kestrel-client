"""Exercise the sky observer's evidence checks independently of the GPU."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from run_sky import STAGES, verify
from run_trial import HEIGHT, WIDTH


class SkyTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(TemporaryDirectory()))
        self.manifest = {"schema": 1, "evidence": "fixture",
                         "frames": {name: "a" * 64 for name in STAGES}}
        self.pixels = {}
        for stage, value in zip(STAGES, [200, 150, 100, 50, 200], strict=True):
            data = bytearray(bytes([5, 10, value]) * WIDTH * HEIGHT)
            for y in range(46, 50):
                start = 3 * (y * WIDTH + 62)
                data[start:start + 12] = bytes([0, 0, value]) * 4
            self.pixels[stage] = data

    def check(self):
        (self.root / "sky.json").write_text(json.dumps(self.manifest), encoding="utf-8")
        with patch("run_sky.read_pixels", side_effect=lambda path, _: self.pixels[path.stem]):
            return verify(self.root)

    def test_only_fixture_evidence(self):
        self.assertEqual(self.check(), self.pixels)
        self.manifest["evidence"] = "reference"
        with self.assertRaisesRegex(ValueError, "synthetic"):
            self.check()

    def test_checks_last_pixel_of_both_patches(self):
        for x, y, name in [(7, 7, "sky"), (65, 49, "marker")]:
            with self.subTest(name=name):
                blue = 3 * (y * WIDTH + x) + 2
                self.pixels["storm"][blue] = 150
                with self.assertRaisesRegex(ValueError, name):
                    self.check()
                self.pixels["storm"][blue] = 100

    def test_restoration_checks_outside_patches(self):
        self.pixels["restored"][-1] ^= 1
        with self.assertRaisesRegex(ValueError, "restored"):
            self.check()

    def test_rejects_sky_in_place_of_marker(self):
        self.pixels["night"][3 * (46 * WIDTH + 62)] = 5
        with self.assertRaisesRegex(ValueError, "marker RGB"):
            self.check()
