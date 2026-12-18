"""Generated NBT only. No access to server files."""
from contextlib import redirect_stderr, redirect_stdout
import gzip
from io import StringIO
import json
import os
from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import server_motion as motion


def tag(kind, name, data):
    return pack(">BH", kind, len(name)) + name + data


def player(pos=(1., 65., -3.), angle=(15., -5.), ground=1, dim=0, uid=1234567, extra=b""):
    return tag(10, b"", b"".join([
        tag(4, b"UUIDMost", pack(">q", -123)),
        tag(4, b"UUIDLeast", pack(">q", uid)),
        tag(9, b"Pos", pack(">Biddd", 6, 3, *pos)),
        tag(9, b"Rotation", pack(">Biff", 5, 2, *angle)),
        tag(1, b"OnGround", pack(">b", ground)),
        tag(3, b"Dimension", pack(">i", dim)), extra, b"\0",
    ]))


class SavedMovement(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.enterContext(patch.object(motion, "ROOT", root))
        self.folder = root / "out" / "local-189"
        self.folder.mkdir(parents=True)
        self.before = self.folder / "private_before.dat"
        self.after = self.folder / "private_after.dat"
        self.before.write_bytes(gzip.compress(player()))

    def run_cli(self, *names):
        out, err = StringIO(), StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            status = motion.main(names or (self.before.name, self.after.name))
        if status:
            self.assertEqual(status, 2)
            self.assertEqual(out.getvalue(), "")
            self.assertEqual(err.getvalue(), "Invalid or incompatible server snapshots.\n")
            return None
        self.assertEqual(err.getvalue(), "")
        return json.loads(out.getvalue())

    def test_only_coordinates_and_signed_delta(self):
        private = tag(8, b"Private", b"\0\x06secret")
        nested = tag(9, b"Inventory", pack(">Bi", 10, 1) +
                     private + tag(1, b"Pos", b"\1") + b"\0")
        arrays = tag(7, b"A", pack(">i", 1) + b"a") + tag(11, b"B", pack(">ii", 1, 5))
        self.after.write_bytes(gzip.compress(player((0.5, 65., -6.), extra=nested + arrays)))
        self.assertEqual(self.run_cli(), {
            "baseline_feet": [1, 65, -3], "movement": {"saved_feet": [.5, 65, -6]},
            "displacement": [-.5, 0, -3],
        })

    def verify(self, pos=(1., 65., -6.), feet=(1., 65., -3.), dimension=0,
               facing=(-180., -5.), end_angle=(179., -4.), saved=None, sign=-1,
               end_extra=b"", mode=0, start_extra=b"", reconnect=None):
        self.before.write_bytes(gzip.compress(player(angle=(181., -6.), extra=start_extra)))
        self.after.write_bytes(gzip.compress(player(pos, angle=end_angle, extra=end_extra)))
        manifest = {"forward_axis": "z", "forward_sign": sign}
        capture = {"spawn": {"dimension": dimension, "facing": list(facing),
                             "feet": list(feet), "mode": mode},
                   "movement": {"saved_feet": list(pos if saved is None else saved)},
                   "reconnect": {"feet": list(pos if reconnect is None else reconnect)}}
        motion.verify_capture(self.before.name, self.after.name, manifest, capture)

    def test_ambiguous_second_position_cannot_mask_stationary_player(self):
        stationary = pack(">Biddd", 6, 3, 1., 65., -3.)
        for name in (b"Pos", b"\xc1\x90os", b"P\xe0\x81\xafs"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.verify(end_extra=tag(9, name, stationary))
            self.assertIsNone(self.run_cli())

    def test_modified_utf8_strings(self):
        # NUL, a two-byte character, a BMP character and a surrogate pair.
        text = b"\xc0\x80\xc2\xa0\xe0\xa0\x80\xed\xa0\xbd\xed\xb8\x80"
        self.verify(end_extra=tag(8, text, pack(">H", len(text)) + text))
        for invalid in (b"\0", b"\x80", b"\xe1\x80", b"\xf0\x9f\x98\x80"):
            extra = tag(8, b"Note", pack(">H", len(invalid)) + invalid)
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                self.verify(end_extra=extra)

    def test_saved_mode_cannot_contradict_spawn(self):
        creative = tag(3, b"playerGameType", pack(">i", 1))
        self.verify(end_extra=creative, mode=1)
        self.assertEqual(set(self.run_cli()), {"baseline_feet", "movement", "displacement"})
        with self.assertRaises(ValueError):
            self.verify(end_extra=creative, mode=0)
        for extra in (creative * 2, tag(1, b"playerGameType", b"\1"),
                      tag(3, b"playerGameType", pack(">i", 4))):
            with self.subTest(extra=extra):
                self.after.write_bytes(gzip.compress(player(extra=extra)))
                self.assertIsNone(self.run_cli())

    def test_direct_record_inclusive_tolerances_and_yaw_wrap(self):
        self.verify(pos=(1.04, 65.03125, -6.), feet=(1., 65., -3.03125))

    def test_reconnect_cannot_erase_saved_advance_within_tolerance(self):
        # Spawn and reconnect can both differ from their saves by 1/32.
        # A reported 3/64 advance may therefore leave us back at baseline.
        lane = dict(feet=(1., 65., -3 + 1 / 32), pos=(1., 65., -3 - 1 / 64))
        for z in (-3, -3 + 1 / 64):
            with self.subTest(z=z), self.assertRaises(ValueError):
                self.verify(**lane, reconnect=(1., 65., z))
        self.verify(**lane, reconnect=(1., 65., -3 - 3 / 64))

    def test_death_evidence_invalidates_either_endpoint(self):
        alive = tag(2, b"DeathTime", pack(">h", 0)) + tag(2, b"Health", pack(">h", 20))
        self.verify(start_extra=alive, end_extra=alive + tag(5, b"HealF", pack(">f", 19.5)))
        for invalid in (tag(2, b"DeathTime", pack(">h", 1)),
                        tag(2, b"Health", pack(">h", 0)),
                        tag(5, b"Health", pack(">f", -1)),
                        tag(5, b"HealF", pack(">f", 0)),
                        tag(5, b"HealF", pack(">f", float("nan"))),
                        tag(5, b"HealF", pack(">f", float("inf"))),
                        tag(1, b"DeathTime", b"\0"), alive * 2):
            for endpoint in ("start_extra", "end_extra"):
                with self.subTest(endpoint=endpoint, invalid=invalid):
                    with self.assertRaises(ValueError):
                        self.verify(**{endpoint: invalid})
                    self.assertIsNone(self.run_cli())

    def test_riding_or_sleep_invalidates_either_endpoint(self):
        riding = tag(10, b"Riding", tag(8, b"id", b"\0\4Boat") + b"\0")
        sleeping = tag(1, b"Sleeping", b"\1")
        awake = tag(1, b"Sleeping", b"\0")
        idle = tag(2, b"SleepTimer", pack(">h", 0))
        nested = tag(10, b"Other", riding + sleeping + b"\0")
        self.verify(start_extra=awake + idle, end_extra=awake + idle + nested)
        for invalid in (riding, tag(1, b"Riding", b"\0"), sleeping, sleeping + idle,
                        tag(2, b"SleepTimer", pack(">h", 1)),
                        awake + tag(2, b"SleepTimer", pack(">h", 100)),
                        tag(2, b"SleepTimer", pack(">h", -1)),
                        tag(1, b"SleepTimer", b"\0"), tag(2, b"Sleeping", b"\0\0"),
                        awake * 2, idle * 2):
            for endpoint in ("start_extra", "end_extra"):
                with self.subTest(endpoint=endpoint, invalid=invalid):
                    with self.assertRaises(ValueError):
                        self.verify(**{endpoint: invalid})
                    self.assertIsNone(self.run_cli())

    def test_direct_record_mismatches(self):
        for changes in (dict(dimension=1), dict(facing=(179., -5.)),
                        dict(end_angle=(178., -5.)), dict(end_angle=(180., -3.)),
                        dict(feet=(1.032, 65., -3.)), dict(saved=(1., 65., -6.00001)),
                        dict(pos=(1., 65.032, -6.)),
                        dict(pos=(1., 65., -3.)), dict(sign=1)):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                self.verify(**changes)

    def test_no_travel_preserved(self):
        self.after.write_bytes(gzip.compress(player()))
        self.assertEqual(self.run_cli()["displacement"], [0, 0, 0])

    def test_wrong_sample(self):
        for raw in (player(uid=1), player(dim=-1), player(ground=0), player(ground=2),
                    player(angle=(0, 91)), player(angle=(float("nan"), 0)),
                    player(pos=(float("inf"), 0, 0)), player(pos=(0, 0, 30000001)),
                    player().replace(b"UUIDMost", b"Unrelated"[:8])):
            self.after.write_bytes(gzip.compress(raw))
            self.assertIsNone(self.run_cli())

    def test_bad_tags(self):
        deep = tag(10, b"", b"") * 33 + bytes(33)
        for raw in (player()[:-1], player() + b"x", player(extra=deep),
                    player(extra=tag(3, b"Dimension", bytes(4))),
                    player(extra=tag(9, b"", pack(">Bi", 1, 65537) + bytes(65537))),
                    player(extra=tag(9, b"", pack(">Bi", 0, 1))),
                    player(extra=tag(7, b"", pack(">i", -1))),
                    player(extra=tag(13, b"", b"")),
                    player().replace(b"Pos\6", b"Pos\5")):
            self.after.write_bytes(gzip.compress(raw))
            self.assertIsNone(self.run_cli())

    def test_gzip_limits_integrity_and_trailing_data(self):
        data = gzip.compress(player())
        for bad in (data[:-1], data + data, data + b"x", data[:-8] + bytes(8),
                    bytes(motion.MAX_FILE + 1), gzip.compress(bytes(motion.MAX_RAW + 1))):
            self.after.write_bytes(bad)
            self.assertIsNone(self.run_cli())

    def test_paths_rejected_before_file_access(self):
        with patch.object(Path, "lstat", side_effect=AssertionError):
            for name in ("../private.dat", "//host/private.dat", r"C:\private.dat",
                         "NUL.dat", "name:private.dat", "private.txt", self.after.name):
                self.assertIsNone(self.run_cli(name, self.after.name))

    def test_hardlink_rejected(self):
        self.after.hardlink_to(self.before)
        self.assertIsNone(self.run_cli())

    def test_equal_content_replacement_at_open_and_after_read(self):
        self.after.write_bytes(self.before.read_bytes())
        info = self.before.stat()
        os.utime(self.after, ns=(info.st_atime_ns, info.st_mtime_ns))
        original = Path.lstat
        for replace_at in (2, 3):
            calls = 0

            def replaced(path):
                nonlocal calls
                if path == self.before:
                    calls += 1
                    if calls == replace_at:
                        return original(self.after)
                return original(path)

            with patch.object(Path, "lstat", replaced):
                self.assertIsNone(self.run_cli())
                self.assertEqual(calls, replace_at)

    def test_wrong_open_handle(self):
        self.after.write_bytes(self.before.read_bytes())
        original = Path.open
        with patch.object(Path, "open", lambda path, mode: original(self.after, mode)):
            self.assertIsNone(self.run_cli())

    def test_missing_file_redacted(self):
        self.assertIsNone(self.run_cli())


if __name__ == "__main__":
    unittest.main()
