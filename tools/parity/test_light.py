"""Offline checks for the synthetic room definitions and measurement contract."""
import unittest

from run_light import CELLS, PHASES, SAMPLES, expected, measure, room


def synthetic(slug):
    return bytearray(value for phase in PHASES[slug] for p in CELLS for value in expected(phase, *p))


class LightChecks(unittest.TestCase):
    def test_order_and_occupancy(self):
        self.assertEqual(len(set(SAMPLES)), 49)
        self.assertEqual(SAMPLES[0], (0, 0, 0))
        self.assertEqual(SAMPLES[8::8],
                         [(-8, 0, 0), (8, 0, 0), (0, -8, 0), (0, 8, 0), (0, 0, -8), (0, 0, 8)])
        for phase in {p for phases in PHASES.values() for p in phases}:
            with self.subTest(phase=phase):
                occupied = [cell != "." for cell in room(phase)]
                self.assertEqual(occupied, [expected(phase, *p)[2] for p in CELLS])

    def test_support_wall_and_lamp_paths(self):
        self.assertEqual(expected("torch", 0, -2, 0), (10, 0, False))
        self.assertEqual(expected("torch", 1, -2, 0), (11, 0, False))
        self.assertEqual(expected("two", 0, 0, 0), (11, 0, False))
        self.assertEqual(expected("two", -4, 0, 0), (15, 0, True))
        self.assertEqual(expected("occlude", 3, 0, 0), (0, 0, False))
        self.assertEqual(expected("occlude", -3, 0, 0), (12, 0, False))

    def test_water_direct_path_then_side_entry(self):
        vertical = [expected("water", 0, y, 0)[1] for y in range(8, -4, -1)]
        self.assertEqual(vertical, [15, 12, 9, 6, 5, 4, 3, 4, 3, 2, 1, 0])
        self.assertEqual(expected("water", 1, 2, 0), (0, 6, True))
        self.assertEqual(expected("water", 1, 1, 0), (0, 5, False))

    def test_reject_missing_stage_or_corrupt_cell_outside_axes(self):
        for slug in ("remove", "reseal"):
            raw = synthetic(slug)
            values = measure(slug, raw)
            self.assertEqual(values["block_light"], [0] * 49)
            self.assertEqual(values["sky_light"], [0] * 49)
            self.assertIs(values["occupied"][17], slug == "remove")
            stride = 3 * len(CELLS)
            with self.assertRaises(ValueError):
                measure(slug, raw[stride:])
            for offset in (0, stride):
                for channel in range(3):
                    modified = raw.copy()
                    modified[offset + 3 * CELLS.index((1, 1, 1)) + channel] ^= 1
                    with self.assertRaises(ValueError):
                        measure(slug, modified)


if __name__ == "__main__":
    unittest.main()
