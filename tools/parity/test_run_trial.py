"""Exercise resource frame checks with authored RGB PNGs."""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

from run_trial import HEIGHT, WIDTH, main, verify_frames
from test_frame_evidence import png

SKY = bytes((36, 50, 67))
BLUE = bytes((0, 0, 149))
GREEN = bytes((0, 149, 0))
RED = bytes((149, 0, 0))
WOOL = bytes((143, 132, 107))


def rectangle(pixels, color, left, top, right, bottom):
    for y in range(top, bottom):
        start = 3 * (y * WIDTH + left)
        pixels[start:start + 3 * (right - left)] = color * (right - left)


class TrialCommandTest(unittest.TestCase):
    def test_retired_generation_exits_with_a_reason_without_starting_cargo(self):
        with patch("subprocess.run") as run:
            with self.assertRaisesRegex(SystemExit, "generation is retired"):
                main()
            run.assert_not_called()


class ResourceFramesTest(unittest.TestCase):
    def setUp(self):
        self.directory = Path(self.enterContext(TemporaryDirectory()))
        background = bytearray(SKY * (WIDTH * HEIGHT))
        rectangle(background, RED, 0, 80, WIDTH, HEIGHT)
        before = background.copy()
        rectangle(before, BLUE, 54, 38, 74, 58)
        rectangle(before, WOOL, 83, 39, 105, 66)
        override = before.copy()
        rectangle(override, GREEN, 54, 38, 74, 58)
        after = before.copy()
        rectangle(after, RED, 54, 38, 74, 58)
        hidden = background.copy()
        rectangle(hidden, RED, 54, 38, 74, 58)
        walked = hidden.copy()
        rectangle(walked, RED, 75, 48, 76, 49)
        restored = walked.copy()
        rectangle(restored, WOOL, 88, 36, 123, 73)

        original = {"state": 48, "section_revision": 2, "entity_revision": 5}
        updated = {"state": 16, "section_revision": 3, "entity_revision": 5}
        fresh = {"state": 16, "section_revision": 1, "entity_revision": 5}
        self.pixels = {
            "before": before, "override": override, "fallback": before.copy(), "after": after,
            "hidden": hidden, "walked": walked, "empty": walked.copy(), "restored": restored,
        }
        self.frames = {}
        for stage, number, revision, observation in (
            ("before", 2, 1, original), ("override", 4, 2, original),
            ("fallback", 6, 3, original), ("after", 8, 3, updated),
            ("hidden", 10, 3, None), ("walked", 12, 3, None),
            ("empty", 1, 1, None), ("restored", 3, 1, fresh),
        ):
            self.frames[stage] = {
                "number": number, "resource_revision": revision,
                "observation": None if observation is None else observation.copy(),
            }
            self.write_frame(stage)

    def write_frame(self, stage, level=6):
        pixels = self.pixels[stage]
        stride = 3 * WIDTH
        rows = b"".join(b"\0" + pixels[i:i + stride] for i in range(0, len(pixels), stride))
        image = png(width=WIDTH, height=HEIGHT, compressed=zlib.compress(rows, level=level))
        (self.directory / f"1-{stage}.png").write_bytes(image)
        self.frames[stage]["frame_sha256"] = sha256(image).hexdigest()

    def verify(self):
        verify_frames(self.directory, self.frames, 1)

    def test_override_and_fallback_keep_observation_and_reload_sequence(self):
        self.verify()
        for stage, revision in (("override", 1), ("after", 2), ("empty", 3), ("fallback", True)):
            with self.subTest(stage=stage, revision=revision):
                original = self.frames[stage]["resource_revision"]
                self.frames[stage]["resource_revision"] = revision
                with self.assertRaisesRegex(ValueError, "resource revision"):
                    self.verify()
                self.frames[stage]["resource_revision"] = original
        self.frames["fallback"]["observation"]["section_revision"] += 1
        with self.assertRaisesRegex(ValueError, "fallback observation changed"):
            self.verify()

    def test_override_rejects_unrelated_changes_and_incomplete_recoloring(self):
        override = self.pixels["override"]
        for x, y in ((0, 0), (92, 47), (0, 90)):
            with self.subTest(x=x, y=y):
                initial = override.copy()
                rectangle(override, GREEN, x, y, x + 1, y + 1)
                self.write_frame("override")
                with self.assertRaisesRegex(ValueError, "override changed pixels outside the marker"):
                    self.verify()
                override[:] = initial
        rectangle(override, BLUE, 54, 38, 55, 39)
        self.write_frame("override")
        with self.assertRaisesRegex(ValueError, "override marker RGB"):
            self.verify()

    def test_fallback_requires_original_png_bytes_even_with_identical_rgb(self):
        self.write_frame("fallback", level=1)
        with self.assertRaisesRegex(ValueError, "fallback PNG differs from before"):
            self.verify()
