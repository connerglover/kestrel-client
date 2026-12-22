# SPDX-License-Identifier: GPL-3.0-only
"""Exercise worker selection and failure evidence with synthetic values only."""
from contextlib import nullcontext, redirect_stderr, redirect_stdout
from dataclasses import replace
from io import StringIO
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

from tools import worker_failure as worker


class SelectionTests(unittest.TestCase):
    def setUp(self):
        self.exe = Path("fixture/kestrel.exe")
        self.first = worker.Candidate(42, 51, 1000, True, self.exe, True)
        self.last = worker.Candidate(41, 50, 2000, True, self.exe, True)
        self.system = Path("fixture/windows/system32")

        def directory(buffer, capacity):
            buffer.value = str(self.system)
            return len(buffer.value)

        self.enterContext(patch.object(worker, "system_directory", directory, create=True))

    def choose(self, candidates, which="earlier"):
        return worker.choose_worker(40, self.exe, candidates, which)

    def test_order_uses_start_times_not_pid_or_assumed_guest_role(self):
        for pair in ([self.first, self.last], [self.last, self.first]):
            self.assertEqual(self.choose(pair), self.first)
            self.assertEqual(self.choose(pair, "later"), self.last)
        for role in ("fps", "keys", "parent", "any"):
            with self.subTest(role=role), self.assertRaises(ValueError):
                self.choose([self.first, self.last], role)

    def test_requires_exactly_two_live_workers(self):
        third = replace(self.last, pid=43, handle=52, started=3000)
        for candidates in ([], [self.first], [self.first, self.last, third]):
            with self.subTest(count=len(candidates)), self.assertRaises(ValueError):
                self.choose(candidates)

    def test_solo_requires_one_verified_child_and_never_the_parent(self):
        self.assertEqual(self.choose([self.first], "solo"), self.first)
        for candidates in ([], [self.first, self.last], [replace(self.first, pid=40)],
                           [replace(self.first, member=False)], [replace(self.first, alive=False)],
                           [replace(self.first, image=Path("other/kestrel.exe"))]):
            with self.subTest(candidates=candidates), self.assertRaises(ValueError):
                self.choose(candidates, "solo")

    def test_only_system_console_host_is_ignored(self):
        jobs = self.enterContext(patch.object(worker, "jobs", create=True))
        jobs.query.return_value = SimpleNamespace(count=3, pids=[40, 41, 42])
        images = {41: self.exe, 42: self.system / "conhost.exe"}
        jobs.identify.side_effect = lambda job, pid: images[pid]
        self.assertEqual(worker.worker_ids("fixture-job", 40, self.exe), {41})
        for unknown in (None, Path("other/conhost.exe"), Path("other/kestrel.exe")):
            images[42] = unknown
            with self.subTest(image=unknown), self.assertRaises(ValueError):
                worker.worker_ids("fixture-job", 40, self.exe)
        jobs.open_query.assert_not_called()
        jobs.w.TerminateProcess.assert_not_called()

    def test_rejects_invalid_identity_even_for_the_unselected_child(self):
        for changes in (
            {"image": Path("other/kestrel.exe")}, {"image": Path("fixture/conhost.exe")},
            {"alive": False}, {"member": False}, {"pid": 40}, {"pid": 0},
            {"handle": 0}, {"started": 0}, {"pid": self.first.pid},
            {"handle": self.first.handle}, {"started": self.first.started},
        ):
            for which in ("earlier", "later"):
                with self.subTest(changes=changes, which=which), self.assertRaises(ValueError):
                    self.choose([self.first, replace(self.last, **changes)], which)

    def test_late_worker_change_blocks_interruption_and_releases_handles(self):
        jobs = self.enterContext(patch.object(worker, "jobs", create=True))
        self.enterContext(patch.object(worker.time, "sleep"))
        jobs.w.WAIT_TIMEOUT = jobs.w.WaitForSingleObject.return_value = 258
        jobs.query.return_value = SimpleNamespace(count=3, pids=[40, 41, 42])
        jobs.identify.return_value = self.exe
        jobs.ok.side_effect = lambda handle: handle
        jobs.open_query.side_effect = lambda access, inherit, pid: pid + 9
        safety = Mock()
        safety.read_bytes.return_value = b"clean\ndisplay=unclean\n"
        identities = {51: self.first, 50: self.last}

        def inspect(job, handle):
            record = identities[handle]
            if jobs.query.call_count > 1 and handle == 51:
                return replace(record, member=False)
            return record

        with patch.object(worker, "inspect", side_effect=inspect):
            with self.assertRaisesRegex(ValueError, "worker changed"):
                worker.interrupt("fixture-job", 49, 40, self.exe, safety, b"clean\n", "earlier")
        jobs.w.TerminateProcess.assert_not_called()
        self.assertCountEqual([call.args[0] for call in jobs.w.CloseHandle.call_args_list], [50, 51])

    def test_wrong_pin_blocks_all_job_operations(self):
        jobs = self.enterContext(patch.object(worker, "jobs", create=True))
        jobs.pinned_executable.side_effect = ValueError("executable SHA-256 mismatch")
        self.enterContext(patch.object(worker, "os", SimpleNamespace(name="nt")))
        self.enterContext(patch.object(sys, "argv", ["worker_failure.py", str(self.exe), "--sha256", "0" * 64]))
        with redirect_stderr(StringIO()), self.assertRaises(SystemExit) as failed:
            worker.main()
        self.assertEqual(failed.exception.code, 1)
        jobs.pinned_executable.assert_called_once_with(self.exe, "0" * 64)
        jobs.observe.assert_not_called()
        jobs.launch_job.assert_not_called()
        jobs.w.TerminateProcess.assert_not_called()

    def test_two_identical_survivors_leave_failed_report(self):
        out = worker.package_dev.ROOT / "out"
        out.mkdir(exist_ok=True)
        worker.package_dev.local_stat(out, directory=True)
        jobs = self.enterContext(patch.object(worker, "jobs", create=True))
        jobs.OUT = Path(self.enterContext(tempfile.TemporaryDirectory(dir=out)))
        jobs.pinned_executable.return_value = nullcontext(self.exe)
        self.enterContext(patch.object(worker, "os", SimpleNamespace(name="nt")))
        self.enterContext(patch.object(sys, "argv", ["worker_failure.py", str(self.exe), "--sha256", "a" * 64]))
        run = self.enterContext(patch.object(worker, "run_case"))
        run.side_effect = lambda exe, path, case: case.update(survivor="keys")
        with redirect_stdout(StringIO()), redirect_stderr(StringIO()), self.assertRaises(SystemExit) as failed:
            worker.main()
        self.assertEqual(failed.exception.code, 1)
        self.assertEqual(run.call_count, 2)
        report, = jobs.OUT.glob("worker-failure-*/report.json")
        self.assertIs(json.loads(report.read_bytes())["passed"], False)


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        self.frame = self.enterContext(patch.object(worker, "check_partial_frame"))
        self.sample = dict(
            exit_code=1, remaining=0, log="Keys guest only.\nPartial diagnostic. Run recover-display ROOT",
            bmp=b"synthetic", manifest_before=b"profiles", manifest_after=b"profiles",
            clean=b"clean\n", dirty=b"clean\ndisplay=unclean\n",
        )

    def test_losing_the_only_worker_requires_exact_failure_and_no_output(self):
        log = "Kestrel: no display sample available. Display worker interrupted. Run recover-display ROOT\n"
        solo = dict(self.sample, log=log, bmp_exists=False)
        del solo["bmp"]
        worker.validate_solo_result(**solo)
        for previous in (
            "display worker interrupted. Run recover-display ROOT\nKestrel: no display sample available\n",
            "Kestrel: no display sample available display worker interrupted. Run recover-display ROOT\n",
        ):
            worker.validate_solo_result(**(solo | {"log": previous}))
        for changes in (
            {"bmp_exists": True}, {"bmp_exists": None}, {"exit_code": 0},
            {"exit_code": True}, {"remaining": 1}, {"manifest_after": b"rewritten"},
            {"dirty": self.sample["clean"]}, {"log": self.sample["log"]},
            {"log": "Kestrel: no display sample available\n"}, {"log": log + "FPS guest only.\n"},
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                worker.validate_solo_result(**(solo | changes))
        self.frame.assert_not_called()

    def test_requires_independent_survivor_and_frame_checks(self):
        for name, role in (("FPS", "fps"), ("Keys", "keys")):
            log = self.sample["log"].replace("Keys", name)
            self.assertEqual(worker.validate_result(**(self.sample | {"log": log})), role)
            self.frame.assert_called_with(self.sample["bmp"], log, role)
        self.frame.side_effect = ValueError("wrong pixels")
        with self.assertRaisesRegex(ValueError, "wrong pixels"):
            worker.validate_result(**self.sample)

    def test_unexpected_survivor_is_not_a_pass(self):
        for role in ("", "Unknown guest only.", "Two embedded Rust/Wasm guests.",
                     "FPS guest only.\nKeys guest only.", "Keys guest only.\nKeys guest only."):
            log = self.sample["log"].replace("Keys guest only.", role)
            with self.subTest(role=role), self.assertRaises(ValueError):
                worker.validate_result(**(self.sample | {"log": log}))
        self.frame.assert_not_called()

    def test_incomplete_or_inconsistent_failure_evidence_is_refused(self):
        dirty = self.sample["dirty"]
        for changes in (
            {"exit_code": 0}, {"exit_code": 73}, {"exit_code": True}, {"remaining": 1},
            {"remaining": False},
            {"log": "Keys guest only.\nRun recover-display ROOT"},
            {"log": "Keys guest only.\nPartial diagnostic"},
            {"manifest_after": b"modified"}, {"dirty": self.sample["clean"]},
            {"dirty": dirty + b"extra"}, {"clean": dirty, "dirty": dirty + b"display=unclean\n"},
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                worker.validate_result(**(self.sample | changes))
