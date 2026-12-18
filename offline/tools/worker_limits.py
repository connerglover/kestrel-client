# SPDX-License-Identifier: GPL-3.0-only
"""Verify live Windows display worker self-reports and one call per role.

Use a trusted CLI extraction under out/ and an independently known executable
SHA-256. The CLI runs with user privileges. Trust its directories and libraries.
This checks queried per-process commit and lifetime user CPU limits, without
exhausting either resource or measuring rolling CPU consumption.
"""
import argparse
import json
import os
from pathlib import Path
import struct
import tempfile

if __package__:
    from . import package_dev
else:
    import package_dev

if os.name == 'nt':
    if __package__:
        from . import worker_counts as jobs
    else:
        import worker_counts as jobs


# JobObjectExtendedLimitInformation: PROCESS_MEMORY | ACTIVE_PROCESS | PROCESS_TIME.
FLAGS = 0x100 | 0x08 | 0x02
MEMORY = 64 * 1024 * 1024
CPU = 10_000_000  # 100 ns units of user time over the entire process lifetime.
FRAME = struct.Struct('<4sBBHQQII')
SAMPLES = {'fps': (1, 144), 'keys': (2, 9)}


def frame(role, op, fuel=0):
    """Independent KSW1 encoding for one handshake and one metered call."""
    if type(role) is not str or role not in SAMPLES:
        raise ValueError('invalid worker role')
    kind, value = SAMPLES[role]
    call = op in (3, 4)
    return FRAME.pack(b'KSW1', op, kind, value if call else 0, 37, int(call), fuel, 0)


def validate_report(payload, pid, role):
    if type(pid) is not int or not 0 < pid <= 0xffffffff:
        raise ValueError('invalid worker PID')
    prefix = f'Kestrel limits v1 pid={pid} flags={FLAGS} memory={MEMORY} cpu={CPU}\n'.encode('ascii')
    if (type(payload) is not bytes or len(payload) != len(prefix) + 2 * FRAME.size
            or not payload.startswith(prefix)):
        raise ValueError('expected exact live worker limits and two frames')
    ready = payload[len(prefix):-FRAME.size]
    reply = payload[-FRAME.size:]
    fuel = FRAME.unpack(reply)[6]
    if ready != frame(role, 2) or not 1 <= fuel <= 50_000 or reply != frame(role, 4, fuel):
        raise ValueError('invalid handshake, reply or fuel')
    return dict(pid=pid, role=role, flags=FLAGS, memory=MEMORY, cpu=CPU, fuel=fuel)


def validate_exit(exit_code, total, active, terminated):
    counts = (exit_code, total, active, terminated)
    if any(type(v) is not int for v in counts) or counts != (0, 1, 0, 0):
        raise ValueError(f'expected one clean worker and no descendants: {counts}')


def run_worker(exe, work, role):
    request = work / f'{role}.request'
    response = work / f'{role}.response'
    with request.open('xb') as stream:
        stream.write(frame(role, 1) + frame(role, 3))

    # launch_job validates the image and outer job membership before resuming.
    # Hold its original handle through validation, even for a fast worker exit.
    args = ['__display-worker', '--limits']
    with jobs.launch_job(exe, args, work, request, response) as (job, process, pid):
        if jobs.w.WaitForSingleObject(process, 10000) != jobs.w.WAIT_OBJECT_0:
            raise TimeoutError('display worker did not exit')
        stats = jobs.query(job, 1, jobs.Accounting)
        code = jobs.w.GetExitCodeProcess(process)
        validate_exit(code, stats.total, stats.active, stats.terminated)
        with package_dev.local_reader(response) as stream:
            report = validate_report(stream.read(256), pid, role)
        report.update(exit_code=code, processes=stats.total, remaining=stats.active,
                      outer_job_limit_terminations=stats.terminated)
        return report


def check(exe, digest):
    work = Path(tempfile.mkdtemp(dir=jobs.OUT, prefix='worker-limits-'))
    package_dev.local_stat(work, directory=True)
    print(work, flush=True)
    report = dict(executable=str(exe), sha256=digest, workers=[], passed=False,
                  units=dict(memory='commit bytes', cpu='lifetime user time in 100 ns units'))
    try:
        for role in SAMPLES:
            result = run_worker(exe, work, role)
            report['workers'].append(result)
            print(role, result, flush=True)
        report['passed'] = True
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
    except (ValueError, OSError, RuntimeError) as exc:
        parser.exit(1, f'Worker limits check failed: {exc}\n')


if __name__ == '__main__':
    main()
