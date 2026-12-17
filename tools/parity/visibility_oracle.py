"""Independent pinhole ray test for the settled render-visibility fixtures.

Coordinates are relative to the eye at (0, 65, 0). The camera faces +Z with
screen right along -X and up along +Y. Sample each pixel once at its center.
Unit markers have disjoint projections and all blockers lie in front of them.
Glass and still water transmit marker visibility without refraction. Lighting,
color, mesh updates and intermediate frames are outside this geometric test.

Boxes are closed. Each corner marker has two tangent center samples at absolute
screen offsets (57.5, 34.5) and (34.5, 57.5). These count as hits here regardless
of a rasterizer's subpixel precision or convention for including edge samples.
"""

import math
from typing import NamedTuple


WIDTH, HEIGHT = 512, 384
FOCAL = (HEIGHT / 2) / math.tan(math.radians(70 / 2))


class Box(NamedTuple):
    xmin: float
    xmax: float
    ymin: float
    ymax: float
    zmin: float
    zmax: float


def _blockers(slug: str) -> list[Box]:
    # Merge adjacent opaque unit cells. The 9x9 wall has integer cell centers
    # -4..4 on both axes, with a front face at z=5.5 and a back face at 6.5.
    if slug in ("unobstructed", "wall-remove", "glass"):
        return []
    if slug == "full-wall":
        return [Box(-4.5, 4.5, -4.5, 4.5, 5.5, 6.5)]
    if slug == "lower-half":
        return [Box(-4.5, 4.5, -4.5, -0.5, 5.5, 6.5)]

    # Half-extents of the rectangular opening in the stone. Water at z=6
    # and its glass enclosure at z=5 and 7 leave all nine center cells clear.
    openings = {
        "center-gap": (0.5, 0.5),
        "horizontal-slot": (4.5, 0.5),
        "vertical-slot": (0.5, 4.5),
        "water": (1.5, 1.5),
        "fence": (1.5, 4.5),
    }
    if slug not in openings:
        raise ValueError(f"Unknown visibility case {slug!r}")
    w, h = openings[slug]
    boxes = []
    if w < 4.5:
        boxes.extend([
            Box(-4.5, -w, -4.5, 4.5, 5.5, 6.5),
            Box(w, 4.5, -4.5, 4.5, 5.5, 6.5),
        ])
    if h < 4.5:
        boxes.extend([
            Box(-w, w, -4.5, -h, 5.5, 6.5),
            Box(-w, w, h, 4.5, 5.5, 6.5),
        ])
    if slug == "fence":
        # Stacked 4/16-square posts and two 2/16-deep rails per unit row.
        for x in (-1, 0, 1):
            boxes.append(Box(x - 2/16, x + 2/16, -4.5, 4.5, 6 - 2/16, 6 + 2/16))
        for y in range(-4, 5):
            bottom = y - 0.5
            for low, high in ((6, 9), (12, 15)):
                boxes.append(Box(-1.5, 1.5, bottom + low/16, bottom + high/16, 6 - 1/16, 6 + 1/16))
    return boxes


def _pixels(size: int, center: int) -> range:
    """Conservative projected interval using both depth faces of a marker."""
    edges = [size / 2 - FOCAL * a / z
             for a in (center - 0.5, center + 0.5) for z in (11.5, 12.5)]
    return range(max(0, math.floor(min(edges))), min(size, math.ceil(max(edges))))


def _hit(box: Box, dx: float, dy: float) -> bool:
    # Ray t * (dx, dy, FOCAL). Keep X/Y ratios independent of trigonometry so
    # exact tangent samples yield equal limits. Even dimensions avoid zero slopes.
    x0, x1 = box.xmin / dx, box.xmax / dx
    y0, y1 = box.ymin / dy, box.ymax / dy
    enter = max(box.zmin / FOCAL, min(x0, x1), min(y0, y1))
    leave = min(box.zmax / FOCAL, max(x0, x1), max(y0, y1))
    return enter <= leave


def _edge(a, b, p):
    return (b[0]-a[0]) * (p[1]-a[1]) - (b[1]-a[1]) * (p[0]-a[0])


def _chain(points):
    hull = []
    for p in points:
        while len(hull) > 1 and _edge(hull[-2], hull[-1], p) <= 0:
            hull.pop()
        hull.append(p)
    return hull[:-1]


def _outline(box: Box):
    # Independent box silhouette, quantized to this probe's eight fractional
    # pixel bits. No mesh data, GPU readback, or per-marker exceptions.
    points = sorted((round(256 * (WIDTH / 2 - FOCAL * x / z)),
                     round(256 * (HEIGHT / 2 - FOCAL * y / z)))
                    for x in (box.xmin, box.xmax) for y in (box.ymin, box.ymax)
                    for z in (box.zmin, box.zmax))
    hull = _chain(points) + _chain(reversed(points))
    # In downward screen coordinates a closed top edge runs right and a
    # closed left edge runs up. All other boundary samples belong outside.
    return [(a, b, (a[1], -a[0]) < (b[1], -b[0])) for a, b in zip(hull, hull[1:] + hull[:1])]


def _covers(outline, point):
    return all(_edge(a, b, point) >= exclusive for a, b, exclusive in outline)


def expected(slug: str, *, raster=False) -> dict[int, set[int]]:
    """Return top-left row-major pixel indices for all IDs, including hidden ones."""
    blockers = _blockers(slug)
    outlines = [_outline(box) for box in blockers] if raster else []
    masks = {}
    for row, y in enumerate((-2, 0, 2)):
        for col, x in enumerate((-2, 0, 2)):
            marker = Box(x - 0.5, x + 0.5, y - 0.5, y + 0.5, 11.5, 12.5)
            silhouette = _outline(marker)
            mask = set()
            masks[1 + col + 3 * row] = mask
            columns = _pixels(WIDTH, x)
            for py in _pixels(HEIGHT, y):
                dy = HEIGHT / 2 - py - 0.5
                for px in columns:
                    dx = WIDTH / 2 - px - 0.5
                    if raster:
                        point = (256 * px + 128, 256 * py + 128)
                        visible = _covers(silhouette, point) and not any(_covers(o, point) for o in outlines)
                    else:
                        visible = _hit(marker, dx, dy) and not any(
                            _hit(box, dx, dy) for box in blockers)
                    if visible:
                        mask.add(py * WIDTH + px)
    return masks
