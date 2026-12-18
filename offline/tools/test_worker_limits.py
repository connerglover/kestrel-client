# SPDX-License-Identifier: GPL-3.0-only
"""Synthetic worker evidence only. No native job, build or guest invocation."""
from contextlib import nullcontext, redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools import worker_limits as limits


PID = 4157
HEADER = b"Kestrel limits v1 pid=4157 flags=266 memory=67108864 cpu=10000000\n"


def sample(role="fps", fuel=12):
    kind, value = {"fps": (1, 144), "keys": (2, 9)}[role]
    # crates/cli/src/wire.rs specifies 32 little-endian bytes per frame.
    ready = struct.pack("<4sBBHQQII", b"KSW1", 2, kind, 0, 37, 0, 0, 0)
    reply = struct.pack("<4sBBHQQII", b"KSW1", 4, kind, value, 37, 1, fuel, 0)
    return HEADER + ready + reply


class WorkerLimitsTests(unittest.TestCase):
    def test_both_guests_at_metering_boundaries(self):
        for role in ("fps", "keys"):
            for fuel in (1, 50_000):
                with self.subTest(role=role, fuel=fuel):
                    self.assertEqual(limits.validate_report(sample(role, fuel), PID, role), {
                        "pid": PID, "role": role, "flags": 266, "memory": 67_108_864,
                        "cpu": 10_000_000, "fuel": fuel,
                    })

    def test_rejects_wrong_process_or_role(self):
        for role in ("keys", "both", "other", None):
            with self.subTest(role=role), self.assertRaises(ValueError):
                limits.validate_report(sample(), PID, role)
        for pid in (0, -1, True, 2**32):
            raw = sample().replace(b"pid=4157", f"pid={pid}".encode())
            with self.subTest(pid=pid), self.assertRaises(ValueError):
                limits.validate_report(raw, pid, "fps")
        with self.assertRaises(ValueError):
            limits.validate_report(sample(), PID + 1, "fps")

    def test_rejects_incomplete_or_ambiguous_limit_headers(self):
        raw = sample()
        for old, new in (
            (b"v1", b"v2"), (b"4157", b"04157"), (b"266", b"264"),
            (b"67108864", b"67108865"), (b"67108864", b"134217728"), (b"10000000", b"0"),
            (b"cpu=", b"cpu=0 cpu="), (b"\n", b"\r\n"), (b"\n", b""),
            (b"Kestrel", b"\xff"), (b"\n", b" extra=private\n"),
        ):
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                limits.validate_report(raw.replace(old, new, 1), PID, "fps")

    def test_rejects_wrong_framing_and_unmetered_replies(self):
        raw = sample()
        for invalid in (b"", HEADER, raw[:-1], raw + b"\0", raw + raw[-32:],
                        HEADER + raw[-32:] + raw[-64:-32], sample(fuel=0), sample(fuel=50_001)):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                limits.validate_report(invalid, PID, "fps")
        # Change each field of Ready and Reply except the separately tested reply fuel.
        for index in (0, 4, 5, 6, 8, 16, 24, 28, 32, 36, 37, 38, 40, 48, 60):
            damaged = bytearray(raw)
            damaged[len(HEADER) + index] ^= 1
            with self.subTest(index=index), self.assertRaises(ValueError):
                limits.validate_report(bytes(damaged), PID, "fps")

    def test_exit_requires_one_cleanly_drained_job(self):
        valid = [0, 1, 0, 0]
        limits.validate_exit(*valid)
        for index, expected in enumerate(valid):
            for wrong in (expected - 1, expected + 1, bool(expected), float(expected)):
                fields = valid.copy()
                fields[index] = wrong
                with self.subTest(index=index, wrong=wrong), self.assertRaises(ValueError):
                    limits.validate_exit(*fields)

    def test_second_worker_timeout_preserves_failed_report(self):
        out = limits.package_dev.ROOT / "out"
        out.mkdir(exist_ok=True)
        limits.package_dev.local_stat(out, directory=True)
        jobs = self.enterContext(patch.object(limits, "jobs", create=True))
        jobs.OUT = Path(self.enterContext(tempfile.TemporaryDirectory(dir=out)))
        jobs.w.WAIT_OBJECT_0 = 0
        jobs.w.WaitForSingleObject.side_effect = [0, 258]  # WAIT_TIMEOUT
        jobs.w.GetExitCodeProcess.return_value = 0
        jobs.query.return_value = SimpleNamespace(total=1, active=0, terminated=0)

        def launch(exe, args, work, request, response):
            self.assertEqual(args, ["__display-worker", "--limits"])
            role = request.stem
            expected = bytearray(sample(role, fuel=0)[-64:])
            expected[4], expected[36] = 1, 3  # Hello, Call
            self.assertEqual(request.read_bytes(), expected)
            response.write_bytes(sample(role))
            return nullcontext((101, 102, PID))

        jobs.launch_job.side_effect = launch
        with redirect_stdout(StringIO()), self.assertRaises(TimeoutError):
            limits.check(Path("fixture/kestrel.exe"), "a" * 64)
        report, = jobs.OUT.glob("worker-limits-*/report.json")
        data = json.loads(report.read_bytes())
        self.assertIs(data["passed"], False)
        self.assertEqual([row["role"] for row in data["workers"]], ["fps"])
        jobs.w.GetExitCodeProcess.assert_called_once()

    def test_rejected_digest_does_not_enter_worker_check(self):
        jobs = self.enterContext(patch.object(limits, "jobs", create=True))
        jobs.pinned_executable.side_effect = ValueError("executable SHA-256 mismatch")
        check = self.enterContext(patch.object(limits, "check"))
        self.enterContext(patch.object(limits, "os", SimpleNamespace(name="nt")))
        argv = ["worker_limits.py", "fixture/kestrel.exe", "--sha256", "0" * 64]
        with patch.object(sys, "argv", argv), redirect_stderr(StringIO()), self.assertRaises(SystemExit) as err:
            limits.main()
        self.assertEqual(err.exception.code, 1)
        jobs.pinned_executable.assert_called_once_with(Path(argv[1]), argv[3])
        check.assert_not_called()
        jobs.launch_job.assert_not_called()
