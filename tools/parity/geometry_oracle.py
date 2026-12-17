"""Perspective coverage of authored axial box fixtures in sixteenths of a block."""

import itertools
import math

from visibility_oracle import _chain, _covers


SIZE = 256
CENTER = SIZE // 2
FOCAL = CENTER / math.tan(math.radians(30))
SUBPIXELS = 256

# Coordinates are (right, up, distance from eye), in target-local units.
CAMERA = {
    "-X": ((2, 1), (1, 1), (0, 1)),
    "+X": ((2, -1), (1, 1), (0, -1)),
    "-Z": ((0, -1), (1, 1), (2, 1)),
    "+Z": ((0, 1), (1, 1), (2, -1)),
    "+Y": ((0, 1), (2, -1), (1, -1)),
}


def _interval(lower, upper, axis, sign, offset):
    return sorted((offset + sign * (lower[axis] - 8), offset + sign * (upper[axis] - 8)))


def _silhouette(horizontal, vertical, depth):
    points = sorted({
        (round(SUBPIXELS * (CENTER + FOCAL * x / z)),
         round(SUBPIXELS * (CENTER - FOCAL * y / z)))
        for x, y, z in itertools.product(horizontal, vertical, depth)
    })
    if len(points) < 3:
        return []
    hull = _chain(points) + _chain(reversed(points))
    if len(hull) < 3:
        return []
    return [(a, b, (a[1], -a[0]) < (b[1], -b[0]))
            for a, b in zip(hull, hull[1:] + hull[:1])]


def expected(boxes, face):
    """Return 256 ASCII rows marking the visible portions of material 1.

    Boxes are [material, x0, y0, z0, x1, y1, z1] and use half-open bounds.
    Ignore empty boxes. Screen coverage follows the visibility oracle's
    eight-bit subpixel quantization and top-left rule, at pixel centers.
    Depth uses the unrounded perspective ray. Fixtures lie ahead of the eye.
    """
    right, up, forward = CAMERA[face]
    framebuffer = [[(math.inf, 0)] * SIZE for _ in range(SIZE)]
    for material, *coordinates in boxes:
        lower, upper = coordinates[:3], coordinates[3:]
        if any(lo >= hi for lo, hi in zip(lower, upper)):
            continue
        horizontal = _interval(lower, upper, *right, 0)
        vertical = _interval(lower, upper, *up, 0)
        depth = _interval(lower, upper, *forward, 64)
        if depth[0] <= 0:
            raise ValueError("Fixture box must lie ahead of the eye")
        outline = _silhouette(horizontal, vertical, depth)
        if not outline:
            continue
        xs, ys = zip(*(edge[0] for edge in outline))
        for row in range(max(0, min(ys) // SUBPIXELS), min(SIZE, max(ys) // SUBPIXELS + 1)):
            y = CENTER - row - 0.5
            y_enter = min(edge * FOCAL / y for edge in vertical)
            for column in range(max(0, min(xs) // SUBPIXELS), min(SIZE, max(xs) // SUBPIXELS + 1)):
                sample = (column * SUBPIXELS + SUBPIXELS // 2, row * SUBPIXELS + SUBPIXELS // 2)
                if _covers(outline, sample):
                    x = column + 0.5 - CENTER
                    x_enter = min(edge * FOCAL / x for edge in horizontal)
                    arrival = max(depth[0], x_enter, y_enter)
                    # Resolve coincident surfaces consistently, favoring the occluder.
                    candidate = (arrival, int(material == 1))
                    if candidate < framebuffer[row][column]:
                        framebuffer[row][column] = candidate
    return ["".join(str(white) for _, white in row) for row in framebuffer]
