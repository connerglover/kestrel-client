# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic diagnostic bitmaps. No process launch, desktop or GPU required."""
import struct
import unittest

from tools.check_partial_frame import check_partial_frame, survivor_role


def log(role):
    guest = 'FPS' if role == 'fps' else 'Keys'
    return ('worker interrupted\r\n'
            '4 recent intervals in us · median 2 · p95 4 · p99 4 · max 4\r\n'
            f'{guest} guest only. No display, live input or gameplay.\r\n')


BACKGROUND = (22, 22, 28)


def paint(image, x, y, width, height, rgb):
    row = bytes(reversed(rgb)) * width
    for v in range(y, y + height):
        start = 54 + ((179 - v) * 640 + x) * 3
        image[start:start + len(row)] = row


def frame(role):
    size = 640 * 180 * 3
    image = bytearray(54 + size)
    struct.pack_into('<2s13I', image, 0, b'BM', len(image), 0, 54, 40, 640,
                     180, 0x180001, 0, size, 0, 0, 0, 0)
    paint(image, 0, 0, 640, 180, BACKGROUND)
    if role == 'fps':
        paint(image, 16, 16, 120, 30, (255, 0, 0))
        paint(image, 24, 24, 3, 14, (255, 255, 255))
    else:
        for i in range(7):
            active = i in (0, 3)
            fill = (242, 124, 53) if active else (0, 255, 0)
            ink = (22, 22, 28) if active else (255, 255, 255)
            paint(image, 16 + 30 * i, 76, 22, 26, fill)
            paint(image, 24 + 30 * i, 84, 4, 10, ink)
    for i, height in enumerate((30, 8, 22, 15)):
        paint(image, 16 + 152 * i, 164 - height, 152, height, (99, 191, 166))
    return image


class PartialFrameTests(unittest.TestCase):
    def test_each_survivor(self):
        for role in ('fps', 'keys'):
            with self.subTest(role=role):
                self.assertEqual(survivor_role(log(role)), role)
                check_partial_frame(bytes(frame(role)), log(role), role)

    def test_missing_or_conflicting_status(self):
        for message in ('', 'not FPS guest only', log('fps') * 2, log('keys') + log('fps'),
                        log('keys') + 'Two embedded Rust/Wasm guests in separate workers'):
            with self.subTest(message=message), self.assertRaises(ValueError):
                survivor_role(message)
        with self.assertRaisesRegex(ValueError, 'role'):
            check_partial_frame(frame('keys'), log('fps'), 'keys')

    def test_bad_bmp(self):
        image = frame('fps')
        for bad in (image[:-1], image + b'!', image[:22] + struct.pack('<i', -180) + image[26:]):
            with self.assertRaisesRegex(ValueError, 'BMP'):
                check_partial_frame(bad, log('fps'), 'fps')

    def test_stale_pixels(self):
        for role, y in (('fps', 101), ('keys', 16)):
            image = frame(role)
            paint(image, 18, y, 1, 1, (255, 255, 255))
            with self.assertRaisesRegex(ValueError, 'Failed guest'):
                check_partial_frame(image, log(role), role)

    def test_bad_panel_or_graph(self):
        cases = (
            ('fps', 16, 16, 120, 30, BACKGROUND, 'background'),
            ('fps', 24, 24, 3, 14, (255, 0, 0), 'FPS text'),
            ('keys', 106, 76, 22, 26, (0, 255, 0), 'D indicator'),
            ('keys', 54, 84, 4, 10, (0, 255, 0), 'A text'),
            ('keys', 16, 134, 608, 30, BACKGROUND, 'Graph'),
            ('fps', 26, 150, 1, 1, BACKGROUND, 'column'),
            ('fps', 16, 134, 152, 30, (242, 124, 53), 'overflow'),
        )
        for role, x, y, width, height, color, error in cases:
            image = frame(role)
            paint(image, x, y, width, height, color)
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                check_partial_frame(image, log(role), role)

    def test_inconsistent_timing(self):
        message = log('fps')
        for bad in (message.replace('median 2', 'median 3'), message.replace('p95 4', 'p95 8'),
                    message.replace('4 recent', '241 recent'), message.replace('max 4', 'max 5')):
            with self.subTest(message=bad), self.assertRaises(ValueError):
                check_partial_frame(frame('fps'), bad, 'fps')

    def test_capped_history_with_two_real_overflows(self):
        image = frame('keys')
        # The last two of 240 intervals exceed p99. Give them five pixels
        # combined, as rasterization rounds their shared boundary.
        paint(image, 16, 134, 608, 30, (99, 191, 166))
        paint(image, 619, 134, 5, 30, (242, 124, 53))
        report = log('keys').replace('4 recent', '240 recent').replace('median 2', 'median 4')
        check_partial_frame(image, report.replace('max 4', 'max 5'), 'keys')


if __name__ == '__main__':
    unittest.main()
