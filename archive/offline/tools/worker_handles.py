# SPDX-License-Identifier: GPL-3.0-only
"""Check the lifetime of a private probe's stdout writer on x64 Windows.

Use a trusted extraction under out/ and a separately known executable digest.
The CLI runs with user privileges. Trust its directory and adjacent libraries.
Interrupt only the probe started here. EOF before either held worker handle
signals is evidence for this pipe alone. Workers may already be shutting down.
"""
import argparse
from contextlib import ExitStack
from dataclasses import replace
import json
import os
from pathlib import Path
import tempfile
import time

if __package__:
    from . import package_dev, worker_failure as identity
else:
    import package_dev
    import worker_failure as identity

if os.name == 'nt':
    if __package__:
        from . import worker_counts as jobs
    else:
        import worker_counts as jobs

STOP_CODE = 75


def validate_observation(parent_pid, exe, before, during, after, held, live):
    if (before, during, after) != ('open', 'open', 'eof'):
        raise ValueError('expected an open stdout pipe until parent exit, then EOF')
    for group in (held, live):
        if not isinstance(group, list) or not all(isinstance(x, identity.Candidate) for x in group):
            raise ValueError('missing worker identities')
        identity.choose_worker(parent_pid, exe, group, 'earlier')
    if held != live:
        raise ValueError('worker identities changed')


def validate_exit(exit_code, active, terminated):
    values = (exit_code, active, terminated)
    if any(type(v) is not int for v in values) or values != (STOP_CODE, 0, 0):
        raise ValueError('expected parent interruption and a drained job')


def peek(reader):
    try:
        data, available, _ = jobs.w.PeekNamedPipe(reader, 1)
    except OSError as error:
        if getattr(error, 'winerror', None) == jobs.w.ERROR_BROKEN_PIPE:
            return 'eof'
        raise
    return 'data' if data or available else 'open'


def hold_pair(stack, job, parent, pid, exe):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if jobs.w.WaitForSingleObject(parent, 2) != jobs.w.WAIT_TIMEOUT:
            raise ValueError('parent stopped before worker startup')
        workers = identity.worker_ids(job, pid, exe)
        if len(workers) >= 2:
            break
    else:
        raise TimeoutError('worker startup timed out')
    if len(workers) != 2:
        raise ValueError('unexpected worker count')

    held = []
    for child in workers:
        # SYNCHRONIZE and PROCESS_QUERY_LIMITED_INFORMATION only.
        handle = jobs.ok(jobs.open_query(0x101000, False, child))
        stack.callback(jobs.w.CloseHandle, handle)
        item = identity.inspect(job, handle)
        if item.pid != child:
            raise ValueError('worker identity changed')
        held.append(item)
    identity.choose_worker(pid, exe, held, 'earlier')
    return held


def observe(exe, work, stdin, report):
    args = ['probe', 'profiles', 'test.bmp']
    safety = work / 'profiles' / 'safety'
    clean = safety.read_bytes()
    with jobs.launch_job(exe, args, work, stdin, work / 'probe.err', stdout_pipe=True) as process:
        job, parent, pid, reader = process
        before = peek(reader)
        with ExitStack() as stack:
            held = hold_pair(stack, job, parent, pid, exe)
            workers = [item.handle for item in held]
            report.update(parent_pid=pid, workers=[item.pid for item in held], before=before)
            # Allow the normal handshakes to settle within the 250 ms sample.
            time.sleep(.080)
            root = identity.inspect(job, parent)
            during = peek(reader)
            report['during'] = during
            if (before != 'open' or during != 'open' or root.alive is not True
                    or root.member is not True or root.pid != pid or root.handle != parent
                    or root.image != exe or identity.DIRTY in clean
                    or safety.read_bytes() != clean + identity.DIRTY
                    or identity.worker_ids(job, pid, exe) != set(report['workers'])
                    or [identity.inspect(job, handle) for handle in workers] != held):
                raise ValueError('missing active probe, unexpected output or worker change')

            # Only the original process handle returned from our private launch.
            jobs.w.TerminateProcess(parent, STOP_CODE)
            if jobs.w.WaitForSingleObject(parent, 5000) != jobs.w.WAIT_OBJECT_0:
                raise TimeoutError('parent did not exit')
            after = peek(reader)
            unsignalled = jobs.w.WaitForMultipleObjects(workers, False, 0) == jobs.w.WAIT_TIMEOUT
            report.update(after=after, both_unsignalled=unsignalled,
                          parent_exit=jobs.w.GetExitCodeProcess(parent))
            # The original handles remain open and cannot switch process identity.
            live = [replace(item, alive=unsignalled) for item in held]
            deadline = time.monotonic() + 2
            stats = jobs.query(job, 1, jobs.Accounting)
            while stats.active and time.monotonic() < deadline:
                time.sleep(.01)
                stats = jobs.query(job, 1, jobs.Accounting)
            report.update(remaining=stats.active, outer_job_limit_terminations=stats.terminated)
            validate_exit(report['parent_exit'], stats.active, stats.terminated)
            if not unsignalled:
                report['outcome'] = 'inconclusive'
                raise ValueError('inconclusive: worker exit raced the pipe check')
            validate_observation(pid, exe, before, during, after, held, live)


def check(exe, digest):
    work = Path(tempfile.mkdtemp(dir=jobs.OUT, prefix='worker-handles-'))
    package_dev.local_stat(work, directory=True)
    print(work, flush=True)
    stdin = work / 'empty'
    stdin.touch(exist_ok=False)
    report = dict(executable=str(exe), sha256=digest, sentinel='stdout', outcome='failed')
    try:
        init = jobs.observe(exe, ['init', 'profiles'], work, stdin, work / 'init.log')
        if init['exit'] != 0 or init['lifetime_children'] or init['active_after_exit']:
            raise ValueError('unexpected profile setup result')
        observe(exe, work, stdin, report)
        report['outcome'] = 'eof before worker handles signalled'
    finally:
        with (work / 'report.json').open('x', encoding='utf8') as stream:
            json.dump(report, stream, indent=2)
    print('PASS', work / 'report.json')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--sha256', required=True, help='trusted executable SHA-256')
    options = parser.parse_args()
    if os.name != 'nt':
        parser.error('requires x64 Windows')
    try:
        with jobs.pinned_executable(options.exe, options.sha256) as exe:
            check(exe, options.sha256.lower())
    except (ValueError, OSError, RuntimeError) as error:
        parser.exit(1, f'Worker handle check: {error}\n')


if __name__ == '__main__':
    main()
