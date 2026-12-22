# SPDX-License-Identifier: GPL-3.0-only
"""Interrupt a single worker in isolated dual and FPS-only probes on x64 Windows.

Use a trusted local extraction below out/ and its independently verified EXE
SHA-256. No PID or process name is accepted as input. The CLI runs with the
user's privileges. Trust the containing directories and adjacent libraries.
"""
import argparse
from contextlib import ExitStack
import ctypes as c
from ctypes.wintypes import DWORD, HANDLE, BOOL, FILETIME
from dataclasses import dataclass
from hashlib import sha256
import json
import os
from pathlib import Path
import tempfile
import time

if __package__:
    from .check_partial_frame import STYLE, check_partial_frame, survivor_role
    from . import package_dev
else:
    from check_partial_frame import STYLE, check_partial_frame, survivor_role
    import package_dev

if os.name == 'nt':
    if __package__:
        from . import worker_counts as jobs
    else:
        import worker_counts as jobs

    process_id = jobs.api('GetProcessId', DWORD, HANDLE)
    process_times = jobs.api('GetProcessTimes', BOOL, HANDLE, *([c.POINTER(FILETIME)] * 4))
    system_directory = jobs.api('GetSystemDirectoryW', DWORD, c.c_wchar_p, DWORD)

STOP_CODE = 74
DIRTY = b'display=unclean\n'


def require(condition, message):
    if not condition:
        raise ValueError(message)


@dataclass(frozen=True)
class Candidate:
    pid: int
    handle: int
    started: int
    member: bool
    image: Path
    alive: bool


def worker_count(which):
    require(which in ('earlier', 'later', 'solo'), 'unknown interruption order')
    return 1 if which == 'solo' else 2


def choose_worker(parent_pid, exe, candidates, which):
    """Vary creation order only to exercise both paths. Infer no role here."""
    require(len(candidates) == worker_count(which), 'unexpected diagnostic worker count')
    for item in candidates:
        require(all(type(v) is int and v > 0 for v in (item.pid, item.handle, item.started))
                and item.pid != parent_pid and item.member is True and item.alive is True
                and item.image == exe, 'unexpected worker identity')
    if which == 'solo':
        return candidates[0]
    left, right = candidates
    require(left.pid != right.pid and left.handle != right.handle and left.started != right.started,
            'ambiguous worker identity or creation order')
    return sorted(candidates, key=lambda x: x.started)[int(which == 'later')]


def validate_failure(exit_code, remaining, manifest_before, manifest_after, clean, dirty):
    require(type(exit_code) is int and exit_code == 1, 'interrupted diagnostic must exit 1')
    require(type(remaining) is int and remaining == 0, 'private job did not drain')
    require(manifest_before == manifest_after, 'profile manifest changed')
    require(DIRTY not in clean and dirty == clean + DIRTY, 'incorrect safety marker')


def validate_solo_result(exit_code, remaining, log, bmp_exists, manifest_before, manifest_after, clean, dirty):
    validate_failure(exit_code, remaining, manifest_before, manifest_after, clean, dirty)
    require(bmp_exists is False, 'image left without a surviving display')
    warning = 'display worker interrupted. Run recover-display ROOT'
    error = 'Kestrel: no display sample available'
    require(log.splitlines() in ([warning, error], [f'{error} {warning}'],
                                  [f'{error}. Display worker interrupted. Run recover-display ROOT']),
            'expected only the recovery warning and no-sample error')


def validate_result(exit_code, remaining, log, bmp, manifest_before, manifest_after, clean, dirty):
    validate_failure(exit_code, remaining, manifest_before, manifest_after, clean, dirty)
    require('Partial diagnostic' in log and 'recover-display' in log, 'missing partial recovery notice')
    role = survivor_role(log)
    require(role in ('fps', 'keys'), 'unknown surviving display')
    check_partial_frame(bmp, log, role)
    return role


def inspect(job, handle):
    member = BOOL()
    jobs.ok(jobs.member(handle, job, c.byref(member)))
    require(member.value, 'handle outside private job')
    name = c.create_unicode_buffer(32768)
    size = DWORD(len(name))
    jobs.ok(jobs.image(handle, 0, name, c.byref(size)))
    times = [FILETIME() for _ in range(4)]
    jobs.ok(process_times(handle, *map(c.byref, times)))
    started = times[0].dwHighDateTime << 32 | times[0].dwLowDateTime
    return Candidate(process_id(handle), handle, started, bool(member.value),
                     Path(name.value).resolve(strict=True),
                     jobs.w.WaitForSingleObject(handle, 0) == jobs.w.WAIT_TIMEOUT)


def worker_ids(job, parent_pid, exe):
    members = jobs.query(job, 3, jobs.JobPids)
    pids = set(members.pids[:members.count])
    require(parent_pid in pids, 'probe already stopped')
    # CREATE_NO_WINDOW can add one hidden system console host per worker.
    directory = c.create_unicode_buffer(32768)
    require(0 < system_directory(directory, len(directory)) < len(directory),
            'system directory unavailable')
    conhost = Path(directory.value) / 'conhost.exe'
    workers = set()
    for pid in pids - {parent_pid}:
        image = jobs.identify(job, pid)
        require(image in (exe, conhost), 'unidentified or unexpected job member')
        if image == exe:
            workers.add(pid)
    return workers


def interrupt(job, parent, parent_pid, exe, safety, clean, which):
    expected = worker_count(which)
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        require(jobs.w.WaitForSingleObject(parent, 2) == jobs.w.WAIT_TIMEOUT,
                'probe exited before interruption point')
        workers = worker_ids(job, parent_pid, exe)
        if len(workers) == expected:
            break
        require(len(workers) < expected, 'unexpected additional worker')
    else:
        raise TimeoutError('expected worker count not reached')

    # Hold handles throughout. Never reopen a process by PID for termination.
    with ExitStack() as held:
        candidates = []
        for pid in workers:
            # SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE.
            handle = jobs.ok(jobs.open_query(0x101001, False, pid))
            held.callback(jobs.w.CloseHandle, handle)
            item = inspect(job, handle)
            require(item.pid == pid, 'unexpected held PID')
            candidates.append(item)
        target = choose_worker(parent_pid, exe, candidates, which)
        partner = next((item for item in candidates if item != target), None)

        # Allow the private handshakes to settle within the >=250 ms probe.
        # There is no external handshake signal. A missed window must fail.
        time.sleep(.080)
        require(safety.read_bytes() == clean + DIRTY, 'missing active display lease')
        require(worker_ids(job, parent_pid, exe) == workers, 'changed worker set')
        require(jobs.w.WaitForSingleObject(parent, 0) == jobs.w.WAIT_TIMEOUT,
                'parent no longer active')
        require([inspect(job, item.handle) for item in candidates] == candidates,
                'worker changed before interruption')
        jobs.w.TerminateProcess(target.handle, STOP_CODE)
        waiting = [(target.handle, 'target'), (parent, 'probe')]
        if partner is not None:
            waiting.append((partner.handle, 'partner'))
        for handle, label in waiting:
            require(jobs.w.WaitForSingleObject(handle, 10000) == jobs.w.WAIT_OBJECT_0,
                    f'{label} exit timed out')
        require(jobs.w.GetExitCodeProcess(target.handle) == STOP_CODE, 'missed target')
        if partner is not None:
            require(jobs.w.GetExitCodeProcess(partner.handle) == 0, 'surviving worker did not exit cleanly')
        until = time.monotonic() + 2
        while jobs.query(job, 1, jobs.Accounting).active and time.monotonic() < until:
            time.sleep(.01)
        return dict(parent_pid=parent_pid, interrupted_pid=target.pid,
                    other_pid=partner.pid if partner else None,
                    parent_exit=jobs.w.GetExitCodeProcess(parent), interrupted_exit=STOP_CODE,
                    other_exit=0 if partner else None, remaining=jobs.query(job, 1, jobs.Accounting).active)


def run_case(exe, directory, case):
    directory.mkdir()
    package_dev.local_stat(directory, directory=True)
    stdin = directory / 'style.kss'
    with stdin.open('x', encoding='ascii', newline='\n') as stream:
        stream.write(STYLE)
    root = directory / 'profiles'
    manifest = root / 'manifest.json'
    safety = root / 'safety'

    solo = case['order'] == 'solo'
    case['selected'] = 'fps' if solo else 'both'
    setup = [('init', []), ('apply', [])]
    if solo:
        setup.append(('displays', ['fps']))
    setup.append(('displays', []))
    for command, args in setup:
        name = '-'.join([command, *args])
        result = jobs.observe(exe, [command, root.name, *args], directory, stdin, directory / f'{name}.log')
        require(result['exit'] == 0 and result['lifetime_children'] == result['active_after_exit'] == 0,
                f'unexpected setup result for {command}')
    require(result['output'].strip() == f"Displays: {case['selected']}", 'unexpected display selection')
    original = manifest.read_bytes()
    clean = safety.read_bytes()
    require(DIRTY not in clean, 'fixture already dirty')
    case['manifest_sha256'] = sha256(original).hexdigest()
    output = directory / 'probe.log'
    image = directory / 'partial.bmp'
    with jobs.launch_job(exe, ['probe', root.name, image.name], directory, stdin, output) as handles:
        case.update(interrupt(*handles, exe, safety, clean, case['order']))
    require(package_dev.local_stat(output).st_size <= 65536, 'oversized diagnostic log')
    evidence = dict(exit_code=case['parent_exit'], remaining=case['remaining'],
                    log=output.read_text(encoding='utf8'), manifest_before=original,
                    manifest_after=manifest.read_bytes(), clean=clean, dirty=safety.read_bytes())
    if solo:
        # Even a dangling link at the output path would violate the no-file check.
        try:
            image.lstat()
        except FileNotFoundError:
            case['bmp_exists'] = False
        else:
            case['bmp_exists'] = True
        validate_solo_result(**evidence, bmp_exists=case['bmp_exists'])
        case['survivor'] = None
    else:
        require(package_dev.local_stat(image).st_size == 54 + 640 * 180 * 3, 'unexpected BMP size')
        bmp = image.read_bytes()
        case['bmp_sha256'] = sha256(bmp).hexdigest()
        case['survivor'] = validate_result(**evidence, bmp=bmp)
    case['profile_preserved'] = True
    case['dirty_marker'] = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--sha256', required=True, help='trusted extracted executable SHA-256')
    options = parser.parse_args()
    if os.name != 'nt':
        parser.error('requires x64 Windows')
    try:
        with jobs.pinned_executable(options.exe, options.sha256) as exe:
            work = Path(tempfile.mkdtemp(dir=jobs.OUT, prefix='worker-failure-'))
            package_dev.local_stat(work, directory=True)
            print(work, flush=True)
            report = dict(executable=str(exe), sha256=options.sha256.lower(), cases=[], passed=False)
            try:
                for order in ('earlier', 'later'):
                    case = dict(order=order)
                    report['cases'].append(case)
                    run_case(exe, work / order, case)
                    print(order, 'survivor', case['survivor'], flush=True)
                require({case['survivor'] for case in report['cases']} == {'fps', 'keys'},
                        'did not demonstrate both surviving roles')
                case = dict(order='solo')
                report['cases'].append(case)
                run_case(exe, work / 'solo', case)
                print('solo no surviving display or output frame', flush=True)
                report['passed'] = True
            finally:
                with (work / 'report.json').open('x', encoding='utf8') as log:
                    json.dump(report, log, indent=2)
            print('PASS', work / 'report.json')
    except (ValueError, OSError, RuntimeError) as exc:
        parser.exit(1, f'Worker failure check failed: {exc}\n')


if __name__ == '__main__':
    main()
