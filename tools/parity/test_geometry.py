"""Analytic spot and whole-frame checks for the geometry oracle."""

import unittest

from geometry_oracle import expected
from run_geometry import mask, STRIDE


CUBE = [1, 0, 0, 0, 16, 16, 16]


class GeometryOracleTests(unittest.TestCase):
    def test_readback_classification_and_missing_support(self):
        background = bytes((36, 50, 67, 255))
        red = bytes((121, 30, 30, 255))
        white = bytes((200, 200, 200, 255))
        scene = background * (STRIDE // 4 - 2)
        self.assertEqual(mask(white + red + scene)[0], "1" + "0" * 255)
        for bad in (white + scene, white + background + scene, bytes(4) + red + scene,
                    bytes((0, 255, 0, 255)) + red + scene):
            with self.assertRaises(ValueError):
                mask(bad)

    def test_cube_projects_to_same_centered_square_from_every_face(self):
        # The near plane is 56 units away. Its 8-unit half-width projects
        # to 31.67 pixels, covering the 64 central pixel centers on each axis.
        square = ["0" * 256] * 96 + ["0" * 96 + "1" * 64 + "0" * 96] * 64 + ["0" * 256] * 96
        for face in ("-X", "+X", "-Z", "+Z", "+Y"):
            with self.subTest(face=face):
                self.assertEqual(expected([CUBE], face), square)

    def test_near_support_wins_but_far_support_does_not(self):
        near = [2, 0, 0, 16, 8, 16, 24]
        far = [2, 0, 0, -8, 8, 16, 0]
        mask = expected([CUBE, near, far], "+Z")
        # At zero yaw the observer on +Z sees +X to the right. The near
        # occluder hides the negative-X half of the target on the left.
        self.assertEqual(mask[128], "0" * 128 + "1" * 32 + "0" * 96)
        self.assertEqual(expected([far, near, CUBE], "+Z"), mask)
        self.assertEqual(expected([far, CUBE], "+Z"), expected([CUBE], "+Z"))

    def test_top_camera_orientation_and_empty_box(self):
        northwest = [1, 0, 0, 0, 8, 16, 8]
        empty = [1, 0, 0, 0, 16, 16, 0]
        mask = expected([empty, northwest], "+Y")
        self.assertEqual(mask[96:128], ["0" * 96 + "1" * 32 + "0" * 128] * 32)
        self.assertEqual(mask[:96] + mask[128:], ["0" * 256] * 224)

    def test_adjacent_parts_leave_no_center_seam(self):
        halves = [[1, 0, 0, 0, 8, 16, 16], [1, 8, 0, 0, 16, 16, 16]]
        for face in ("-X", "+X", "-Z", "+Z", "+Y"):
            with self.subTest(face=face):
                self.assertEqual(expected(halves, face), expected([CUBE], face))


if __name__ == "__main__":
    unittest.main()
