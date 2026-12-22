# SPDX-License-Identifier: GPL-3.0-only
"""Use synthetic pipe observations and identities. Never open a process."""
from contextlib import ExitStack, nullcontext, redirect_stderr
from dataclasses import replace
from io import StringIO
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, patch

from tools import worker_handles as handles
from tools.worker_failure import Candidate


class WorkerHandleTests(unittest.TestCase):
    def setUp(self):
        self.exe = Path("fixture/kestrel.exe")
        self.first = Candidate(42, 51, 1000, True, self.exe, True)
        self.second = Candidate(41, 50, 2000, True, self.exe, True)
        self.pair = [self.first, self.second]

    def observe(self, **changes):
        record = dict(before="open", during="open", after="eof",
                      held=self.pair, live=self.pair.copy())
        handles.validate_observation(40, self.exe, **(record | changes))

    def test_eof_only_after_parent_exit(self):
        self.observe()
        for phase, wrong in (("before", "eof"), ("during", "eof"), ("after", "open")):
            for value in (wrong, None, "timeout", "data", "error", b"eof", False):
                with self.subTest(phase=phase, value=value), self.assertRaises(ValueError):
                    self.observe(**{phase: value})

    def test_only_broken_pipe_counts_as_eof(self):
        jobs = self.enterContext(patch.object(handles, "jobs", create=True))
        jobs.w.ERROR_BROKEN_PIPE = 109
        peek = jobs.w.PeekNamedPipe
        for reply, state in (((b"", 0, 0), "open"), ((b"x", 0, 0), "data"), ((b"", 1, 0), "data")):
            peek.return_value = reply
            self.assertEqual(handles.peek(81), state)
        error = OSError("synthetic pipe failure")
        error.winerror = 109
        peek.side_effect = error
        self.assertEqual(handles.peek(81), "eof")
        error.winerror = 6  # Invalid handle
        with self.assertRaises(OSError):
            handles.peek(81)

    def test_worker_identity_change_releases_both_query_handles(self):
        jobs = self.enterContext(patch.object(handles, "jobs", create=True))
        jobs.w.WAIT_TIMEOUT = jobs.w.WaitForSingleObject.return_value = 258
        jobs.ok.side_effect = lambda handle: handle
        jobs.open_query.side_effect = [51, 50]
        self.enterContext(patch.object(handles.identity, "worker_ids", return_value=[42, 41]))
        observed = [self.first, replace(self.second, pid=43)]
        self.enterContext(patch.object(handles.identity, "inspect", side_effect=observed))
        with self.assertRaises(ValueError), ExitStack() as stack:
            handles.hold_pair(stack, 71, 72, 40, self.exe)
        self.assertEqual([call.args for call in jobs.w.CloseHandle.call_args_list], [(50,), (51,)])
        for call in jobs.open_query.call_args_list:
            self.assertEqual(call.args[:2], (0x101000, False))
        jobs.w.TerminateProcess.assert_not_called()

    def test_both_snapshots_require_two_distinct_workers(self):
        third = replace(self.second, pid=43, handle=52, started=3000)
        for group in ([], [self.first], [self.first, self.first], self.pair + [third],
                      [self.first, None], [self.first, "invalid"]):
            with self.subTest(group=group), self.assertRaises(ValueError):
                self.observe(held=group, live=group.copy())

    def test_matching_invalid_snapshots_cannot_prove_noninheritance(self):
        for changes in (
            {"pid": 40}, {"pid": 0}, {"handle": 0}, {"started": 0},
            {"pid": self.first.pid}, {"handle": self.first.handle},
            {"member": False}, {"alive": False}, {"member": 1}, {"alive": 1},
            {"image": Path("other/kestrel.exe")},
        ):
            pair = [self.first, replace(self.second, **changes)]
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                self.observe(held=pair, live=pair.copy())

    def test_eof_with_replaced_or_departed_worker_is_inconclusive(self):
        for changes in (
            {"pid": 43}, {"handle": 52}, {"started": 3000},
            {"member": False}, {"alive": False}, {"member": 1}, {"alive": 1},
            {"image": Path("other/kestrel.exe")},
        ):
            for phase in ("held", "live"):
                pair = [replace(self.first, **changes), self.second]
                with self.subTest(phase=phase, changes=changes), self.assertRaises(ValueError):
                    self.observe(**{phase: pair})

    def test_requires_controlled_parent_exit_and_drained_job(self):
        handles.validate_exit(75, 0, 0)
        for fields in (
            (0, 0, 0), (74, 0, 0), (75.0, 0, 0), (75, 1, 0), (75, 0, 1),
            (75, False, 0), (75, 0, False), (75, -1, 0), (75, 0, -1),
        ):
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                handles.validate_exit(*fields)

    def test_stale_identity_or_exit_racing_eof_cannot_pass(self):
        jobs = self.enterContext(patch.object(handles, "jobs", create=True))
        jobs.launch_job.return_value = nullcontext((71, 72, 40, 81))
        jobs.w.WAIT_OBJECT_0 = jobs.w.WaitForSingleObject.return_value = 0
        jobs.w.WAIT_TIMEOUT = 258
        jobs.w.GetExitCodeProcess.return_value = 75
        jobs.query.return_value = SimpleNamespace(active=0, terminated=0)
        work = MagicMock()
        safety = (work / "profiles" / "safety").read_bytes
        parent = Candidate(40, 72, 900, True, self.exe, True)
        self.enterContext(patch.object(handles.time, "sleep"))
        self.enterContext(patch.object(handles, "hold_pair", return_value=self.pair))
        self.enterContext(patch.object(handles.identity, "worker_ids", return_value={41, 42}))
        inspect = self.enterContext(patch.object(handles.identity, "inspect"))
        peek = self.enterContext(patch.object(handles, "peek"))
        cases = (
            (replace(parent, member=False), self.second, 258),
            (replace(parent, handle=73), self.second, 258),
            (parent, replace(self.second, alive=False), 258),
            (parent, self.second, 0),
            (parent, self.second, 1),
        )
        for root, worker, signalled in cases:
            with self.subTest(root=root, worker=worker, wait_result=signalled):
                jobs.w.TerminateProcess.reset_mock()
                jobs.w.WaitForMultipleObjects.return_value = signalled
                safety.side_effect = [b"clean\n", b"clean\ndisplay=unclean\n"]
                inspect.side_effect = [root, self.first, worker]
                peek.side_effect = ["open", "open", "eof"]
                report = {}
                with self.assertRaises(ValueError):
                    handles.observe(self.exe, work, work / "empty", report)
                if root != parent or worker != self.second:
                    jobs.w.TerminateProcess.assert_not_called()
                else:
                    jobs.w.TerminateProcess.assert_called_once_with(72, 75)
                    self.assertEqual(report["outcome"], "inconclusive")

    def test_wrong_executable_pin_prevents_sentinel_setup(self):
        jobs = self.enterContext(patch.object(handles, "jobs", create=True))
        jobs.pinned_executable.side_effect = ValueError("executable SHA-256 mismatch")
        check = self.enterContext(patch.object(handles, "check"))
        self.enterContext(patch.object(handles, "os", SimpleNamespace(name="nt")))
        argv = ["worker_handles.py", str(self.exe), "--sha256", "0" * 64]
        with patch.object(sys, "argv", argv), redirect_stderr(StringIO()), self.assertRaises(SystemExit) as err:
            handles.main()
        self.assertEqual(err.exception.code, 1)
        jobs.pinned_executable.assert_called_once_with(self.exe, argv[3])
        check.assert_not_called()
        jobs.launch_job.assert_not_called()
