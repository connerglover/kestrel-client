# SPDX-License-Identifier: GPL-3.0-only
"""Verify the fixed-style, single-survivor diagnostic without launching anything."""
import re
import struct

STYLE = (
    '#fps { x:16px; y:16px; font-size:18px; padding:6px; color:#ffffff; background:#ff0000; }\n'
    '#keys { x:16px; y:76px; font-size:14px; padding:6px; color:#ffffff; background:#00ff00; }\n'
)
WIDTH, HEIGHT = 640, 180
SIZE = WIDTH * HEIGHT * 3
HEADER = struct.pack('<2sI4xIIiiHHII16x', b'BM', 54 + SIZE, 54, 40, WIDTH, HEIGHT, 1, 24, 0, SIZE)
RED, GREEN, WHITE = b'\xff\0\0', b'\0\xff\0', b'\xff\xff\xff'
ORANGE = (242, 124, 54)


def survivor_role(stdout: str) -> str:
    """Read one unambiguous guest status from the combined probe log."""
    roles = {'FPS guest only': 'fps', 'Keys guest only': 'keys'}
    statuses = [line.split('.', 1)[0] for line in stdout.splitlines()
                if 'guest only' in line or 'Two embedded Rust/Wasm guests' in line]
    if len(statuses) != 1 or statuses[0] not in roles:
        raise ValueError('Expected exactly one surviving guest status')
    return roles[statuses[0]]


def _near(actual, expected):
    # Linear RGBA8 storage quantizes dark sRGB channels.
    return all(abs(a - b) <= 3 for a, b in zip(actual, expected, strict=True))


def _graph(rgb, backdrop, stdout):
    pattern = (r'(\d+) recent intervals in us · median (\d+) · p95 (\d+)'
               r' · p99 (\d+) · max (\d+)')
    reports = re.findall(pattern, stdout)
    if len(reports) != 1:
        raise ValueError('Expected one interval summary')
    count, median, p95, p99, peak = map(int, reports[0])
    if not (1 <= count <= 240 and median <= p95 <= p99 <= peak and p99 > 0):
        raise ValueError('Invalid interval summary')

    columns = []
    for x in range(16, 624):
        if rgb(x, 133) != backdrop or rgb(x, 164) != backdrop:
            raise ValueError('Graph exceeds vertical bounds')
        fill = rgb(x, 163)
        slow = _near(fill, ORANGE)
        if fill != backdrop and not slow and not _near(fill, (99, 191, 166)):
            raise ValueError('Unexpected graph color')
        height = 0
        for y in range(134, 164):
            pixel = rgb(x, y)
            if pixel != backdrop and pixel == fill:
                height += 1
            elif height or pixel != backdrop:
                raise ValueError('Broken graph column')
        if slow and height != 30:
            raise ValueError('Short overflow column')
        columns.append((height, slow))

    # Fractional bar widths rasterize to different numbers of columns.
    # Check one center column per interval against the reported ranks.
    bars = [columns[(2 * i + 1) * 608 // (2 * count)] for i in range(count)]
    warnings = sum(slow for _, slow in bars)
    if bool(warnings) != (peak > p99) or warnings > count // 100:
        raise ValueError('Graph overflow disagrees with summary')
    heights = sorted(height for height, _ in bars)
    for rank, duration in ((50, median), (95, p95), (99, p99), (100, peak)):
        height = heights[(count * rank + 99) // 100 - 1]
        if abs(height - 30 * min(duration, p99) / p99) > .51:
            raise ValueError(f'Graph disagrees with p{rank}')


def check_partial_frame(bmp: bytes, stdout: str, survivor: str) -> None:
    """Raise ValueError on a stale panel, missing survivor, or invalid graph."""
    if survivor_role(stdout) != survivor:
        raise ValueError('Unexpected surviving role')
    if len(bmp) != 54 + SIZE or bmp[:54] != HEADER:
        raise ValueError('Expected uncompressed bottom-up 640x180 RGB24 BMP')

    def rgb(x, y):
        pos = 54 + 3 * ((HEIGHT - 1 - y) * WIDTH + x)
        return bmp[pos:pos + 3][::-1]

    backdrop = rgb(0, 0)
    if not _near(backdrop, (19, 22, 28)):
        raise ValueError('Unexpected probe backdrop')
    first, end = (76, 102) if survivor == 'fps' else (16, 46)
    hidden = bmp[54 + (HEIGHT - end) * WIDTH * 3:54 + (HEIGHT - first) * WIDTH * 3]
    if hidden != backdrop[::-1] * (WIDTH * (end - first)):
        raise ValueError('Failed guest left visible pixels')

    if survivor == 'fps':
        if not all(rgb(x, 19) == RED for x in range(22, 88)):
            raise ValueError('Missing FPS background')
        if not any(rgb(x, y) == WHITE for y in range(22, 40) for x in range(22, 180)):
            raise ValueError('Missing FPS text')
    else:
        for i, key in enumerate('WASDJLR'):
            x = 22 + 30 * i
            active = key in 'WD'
            fill = rgb(x, 78)
            if not (_near(fill, ORANGE) if active else fill == GREEN):
                raise ValueError(f'Unexpected {key} indicator')
            # The active text (18, 21, 26) rounds to (22, 22, 28)
            # through linear RGBA8. Check both fill and ink inside the key.
            ink = (22, 22, 28) if active else WHITE
            body = [rgb(u, v) for v in range(82, 96) for u in range(x, x + 10)]
            if fill not in body or not any(_near(pixel, ink) for pixel in body):
                raise ValueError(f'Missing {key} text')
    _graph(rgb, backdrop, stdout)
