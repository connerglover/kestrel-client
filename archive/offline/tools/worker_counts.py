# SPDX-License-Identifier: GPL-3.0-only
"""Check display worker counts and pixels on x64 Windows 10+.

Supply an independently trusted CLI extraction in a private out/ subdirectory
and the expected SHA-256 of kestrel.exe (not its ZIP). This runs native code
with user privileges. Trust the containing directories and adjacent libraries.
A pin prevents accidental substitution, but cannot protect a compromised host.
"""
import argparse
from collections import Counter
from contextlib import contextmanager, ExitStack
import ctypes as c
from ctypes.wintypes import HANDLE, DWORD, BOOL, LPWSTR, WORD
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import time

if os.name != 'nt':
    raise SystemExit('Worker counting requires x64 Windows 10 or later')

import _winapi as w
import msvcrt

if __package__:
    from . import package_dev
else:
    import package_dev

OUT = package_dev.ROOT / 'out'
JOB_STOP_CODE = 73
_PINNED = {}

kernel = c.WinDLL('kernel32', use_last_error=True)
PTR = c.c_void_p
SIZE = c.c_size_t


def api(name, result, *args):
    fn = getattr(kernel, name)
    fn.argtypes = args
    fn.restype = result
    return fn


job_create = api('CreateJobObjectW', HANDLE, PTR, LPWSTR)
job_set = api('SetInformationJobObject', BOOL, HANDLE, DWORD, PTR, DWORD)
job_add = api('AssignProcessToJobObject', BOOL, HANDLE, HANDLE)
job_query = api('QueryInformationJobObject', BOOL, HANDLE, DWORD, PTR, DWORD, PTR)
resume = api('ResumeThread', DWORD, HANDLE)
open_query = api('OpenProcess', HANDLE, DWORD, BOOL, DWORD)
member = api('IsProcessInJob', BOOL, HANDLE, HANDLE, c.POINTER(BOOL))
image = api('QueryFullProcessImageNameW', BOOL, HANDLE, DWORD, LPWSTR, c.POINTER(DWORD))


class Limits(c.Structure):
    _fields_ = [('time', c.c_int64 * 2), ('flags', DWORD), ('working_set', SIZE * 2),
                ('process_limit', DWORD), ('affinity', SIZE), ('priority', DWORD),
                ('scheduler', DWORD), ('io', c.c_uint64 * 6), ('memory', SIZE * 4)]


class JobPids(c.Structure):
    _fields_ = [('assigned', DWORD), ('count', DWORD), ('pids', SIZE * 16)]


class Accounting(c.Structure):
    _fields_ = [('times', c.c_int64 * 4), ('faults', DWORD), ('total', DWORD),
                ('active', DWORD), ('terminated', DWORD)]


def ok(value):
    if not value:
        raise c.WinError(c.get_last_error())
    return value


def require(test, message):
    if not test:
        raise RuntimeError(message)


def query(job, kind, typ):
    info = typ()
    ok(job_query(job, kind, c.byref(info), c.sizeof(info), None))
    return info


def identify(job, pid):
    # Only PIDs returned by this private job. Confirm membership before reading the image.
    handle = open_query(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        return None
    try:
        inside = BOOL()
        ok(member(handle, job, c.byref(inside)))
        if not inside.value:
            return None
        name = c.create_unicode_buffer(32768)
        size = DWORD(len(name))
        ok(image(handle, 0, name, c.byref(size)))
        return Path(name.value).resolve(strict=True)
    finally:
        w.CloseHandle(handle)


create_file = api('CreateFileW', HANDLE, LPWSTR, DWORD, DWORD, PTR, DWORD, DWORD, HANDLE)
initialize = api('InitializeProcThreadAttributeList', BOOL, PTR, DWORD, DWORD, c.POINTER(SIZE))
attribute = api('UpdateProcThreadAttribute', BOOL, PTR, DWORD, SIZE, PTR, SIZE, PTR, PTR)
release = api('DeleteProcThreadAttributeList', None, PTR)
create_process = api('CreateProcessW', BOOL, LPWSTR, LPWSTR, PTR, PTR, BOOL, DWORD,
                     PTR, LPWSTR, PTR, PTR)
stop = api('TerminateJobObject', BOOL, HANDLE, DWORD)


class Startup(c.Structure):
    """STARTUPINFOEXW, with no GUI startup settings."""
    _fields_ = [('cb', DWORD), ('names', LPWSTR * 3), ('layout', DWORD * 7),
                ('flags', DWORD), ('show', WORD), ('reserved', WORD), ('extra', PTR),
                ('stdin', HANDLE), ('stdout', HANDLE), ('stderr', HANDLE), ('attributes', PTR)]


class Process(c.Structure):
    _fields_ = [('process', HANDLE), ('thread', HANDLE), ('pid', DWORD), ('tid', DWORD)]


def inside_out(path):
    path = Path(path).absolute()
    require(path.is_relative_to(OUT) and '..' not in path.parts and
            all(':' not in part and part.rstrip('. ') == part for part in path.relative_to(OUT).parts),
            'expected a local path below out/')
    return path


@contextmanager
def pinned_executable(path, sha256):
    """Hold the verified executable read-only, denying writes and deletion during this run."""
    require(c.sizeof(Limits) == 144 and c.sizeof(Startup) == 112, 'use x64 Python on Windows')
    require(re.fullmatch(r'[0-9a-fA-F]{64}', sha256), 'expected a 64-digit executable SHA-256')
    exe = inside_out(path)
    require(exe.name.lower() == 'kestrel.exe' and exe.parent != OUT, 'expected private extraction')
    info = package_dev.local_stat(exe)
    require(info.st_nlink == 1 and 0 < info.st_size <= 128 * 1024 * 1024,
            'expected one ordinary executable of at most 128 MiB')
    require(exe.resolve(strict=True) == exe and exe not in _PINNED, 'unexpected executable path')
    # GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT.
    handle = create_file(str(exe), 0x80000000, 1, None, 3, 0x00200000, None)
    ok(handle != HANDLE(-1).value)
    try:
        fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
    except BaseException:
        w.CloseHandle(handle)
        raise
    with os.fdopen(fd, 'rb') as stream:
        require(os.path.samestat(info, os.fstat(fd)), 'executable changed before pin')
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        require(digest == sha256.lower(), 'executable SHA-256 mismatch')
        _PINNED[exe] = info
        try:
            yield exe
        finally:
            _PINNED.pop(exe)


def terminate_job(job, timeout=2):
    if query(job, 1, Accounting).active:
        ok(stop(job, JOB_STOP_CODE))
        deadline = time.monotonic() + timeout
        while query(job, 1, Accounting).active:
            require(time.monotonic() < deadline, 'job drain timeout')
            time.sleep(.01)


def _environment(directory, env):
    allowed = {'SYSTEMROOT', 'WINDIR', 'SYSTEMDRIVE', 'TEMP', 'TMP'}
    if env is None:
        env = {k: os.environ[k] for k in ('SystemRoot', 'WINDIR', 'SystemDrive') if k in os.environ}
    require(all(k.upper() in allowed and '\0' not in str(v) for k, v in env.items()),
            'unexpected environment variable')
    fields = {k.upper(): str(v) for k,v in env.items()}
    fields.update(TEMP=str(directory), TMP=str(directory))
    return c.create_unicode_buffer('\0'.join(f'{k}={v}' for k,v in sorted(fields.items())) + '\0')


@contextmanager
def launch_job(exe, args, directory, stdin, output, *, env=None, stdout_pipe=False):
    """Create the CLI inside an unnamed job before its primary thread can run.

    stdout_pipe adds a borrowed read handle to the yielded tuple. The output
    file then receives only stderr. The caller must bound any stdout traffic.
    """
    require(exe in _PINNED, 'call pinned_executable before launching')
    directory = inside_out(directory)
    require(directory != OUT, 'expected a private working directory')
    package_dev.local_stat(directory, directory=True)
    stdin, output = inside_out(stdin), inside_out(output)
    require(stdin.parent == output.parent == directory, 'expected private I/O files')
    package_dev.local_stat(stdin)
    block = _environment(directory, env)
    with ExitStack() as cleanup:
        job = ok(job_create(None, None))
        cleanup.callback(w.CloseHandle, job)
        limits = Limits(flags=0x2000)  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        ok(job_set(job, 9, c.byref(limits), c.sizeof(limits)))
        cleanup.callback(terminate_job, job)
        result = Process()
        try:
            with stdin.open('rb') as src, output.open('xb') as dst, ExitStack() as launch:
                inherited = [msvcrt.get_osfhandle(src.fileno()), msvcrt.get_osfhandle(dst.fileno())]
                if stdout_pipe:
                    reader, writer = w.CreatePipe(None, 0)
                    cleanup.callback(w.CloseHandle, reader)
                    launch.callback(w.CloseHandle, writer)
                    inherited.append(writer)
                handles = (HANDLE * len(inherited))(*inherited)
                for handle in handles:
                    os.set_handle_inheritable(handle, True)
                size = SIZE()
                initialize(None, 2, 0, c.byref(size))
                require(0 < size.value < 65536, 'unexpected process attribute buffer size')
                attrs = c.create_string_buffer(size.value)
                ok(initialize(attrs, 2, 0, c.byref(size)))
                try:
                    # Inherit only our I/O. JOB_LIST applies membership at creation,
                    # closing the force-kill gap before AssignProcessToJobObject.
                    jobs = (HANDLE * 1)(job)
                    ok(attribute(attrs, 0, 0x20002, handles, c.sizeof(handles), None, None))
                    ok(attribute(attrs, 0, 0x2000D, jobs, c.sizeof(jobs), None, None))
                    info = Startup(cb=c.sizeof(Startup), flags=subprocess.STARTF_USESTDHANDLES,
                                   stdin=handles[0], stdout=handles[-1], stderr=handles[1],
                                   attributes=c.addressof(attrs))
                    # EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT |
                    # DETACHED_PROCESS | CREATE_SUSPENDED. No shell, no attached console.
                    command = c.create_unicode_buffer(subprocess.list2cmdline([str(exe), *args]))
                    require(os.path.samestat(_PINNED[exe], package_dev.local_stat(exe)),
                            'executable path changed')
                    ok(create_process(str(exe), command, None, None, True, 0x8040C, block,
                                      str(directory), c.byref(info), c.byref(result)))
                finally:
                    release(attrs)
        finally:
            if result.process:
                cleanup.callback(w.CloseHandle, result.process)
            if result.thread:
                cleanup.callback(w.CloseHandle, result.thread)
        require(identify(job, result.pid) == exe, 'unexpected job root')
        require(resume(result.thread) == 1, 'unexpected primary thread suspend count')
        if stdout_pipe:
            yield job, result.process, result.pid, reader
        else:
            yield job, result.process, result.pid


def observe(exe, args, directory, stdin, output, *, env=None):
    with launch_job(exe, args, directory, stdin, output, env=env) as (job, proc, root_pid):
        seen = {}
        maximum = workers = 0
        deadline = time.monotonic() + 35
        while True:
            ids = query(job, 3, JobPids)
            children = set(ids.pids[:ids.count]) - {root_pid}
            maximum = max(maximum, len(children))
            for child in children - seen.keys():
                path = identify(job, child)
                if path is not None:
                    seen[child] = str(path)
            workers = max(workers, sum(Path(seen[p]) == exe for p in children if p in seen))
            if w.WaitForSingleObject(proc, 3) == w.WAIT_OBJECT_0:
                break
            require(time.monotonic() < deadline, 'probe timeout')
        accounting = query(job, 1, Accounting)
        # A Windows console host can finish asynchronously after a child exits.
        until = time.monotonic() + 1
        while accounting.active and time.monotonic() < until:
            time.sleep(.01)
            accounting = query(job, 1, Accounting)
        with output.open(encoding='utf8', errors='replace') as log:
            if args == ['--help']:
                text = log.read(65537)
                require(len(text) <= 65536, 'cannot identify supported probes from truncated help')
            else:
                text = log.read(4096)
        # TotalTerminatedProcesses reports job-limit violations only.
        return dict(command=args, pid=root_pid, exit=w.GetExitCodeProcess(proc),
                    observed=seen, peak_children=maximum, peak_workers=workers,
                    lifetime_children=accounting.total - 1, active_after_exit=accounting.active,
                    job_terminations=accounting.terminated, output=text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--sha256', required=True, help='trusted extracted executable digest')
    options = parser.parse_args()
    try:
        with pinned_executable(options.exe, options.sha256) as exe:
            check(exe, options.sha256.lower())
    except (OSError, ValueError, RuntimeError) as exc:
        parser.exit(1, f'Worker check failed: {exc}\n')


def profile_snapshot(directory):
    """Include the safety marker, writer lock and any stray staging files."""
    package_dev.local_stat(directory, directory=True)
    files = {}
    for path in directory.iterdir():
        with package_dev.local_reader(path) as stream:
            info = os.fstat(stream.fileno())
            files[path.name] = dict(inode=info.st_ino, modified_ns=info.st_mtime_ns,
                                    sha256=hashlib.file_digest(stream, 'sha256').hexdigest())
    require({'safety', 'writer.lock', 'manifest.json'} <= files.keys(), 'incomplete test profile')
    return files


def check(exe, expected):
    run = Path(tempfile.mkdtemp(dir=OUT, prefix='worker-check-'))
    package_dev.local_stat(run, directory=True)
    print(run, flush=True)
    stdin = run / 'style.kss'
    with stdin.open('x', encoding='ascii') as source:
        source.write('#fps { x:16px; y:16px; padding:6px; background:#ff0000; }\n'
                     '#keys { x:16px; y:76px; padding:6px; background:#00ff00; }\n')
    report = dict(executable=str(exe), sha256=expected, commands=[], passed=False)

    def launch(*args, expected=0, refusal=None):
        result = observe(exe, list(args), run, stdin, run / f"{len(report['commands']):02}.log")
        report['commands'].append(result)
        print(*args, result['exit'], result['observed'], flush=True)
        if refusal:
            require(result['exit'] == 1 and refusal in result['output'].lower(),
                    f'expected explicit refusal: {result}')
        else:
            require(result['exit'] == 0, f'command failed: {result}')
        # CREATE_NO_WINDOW worker launches may also create hidden Windows console hosts.
        conhost = Path(os.environ['SystemRoot']) / 'System32' / 'conhost.exe'
        result['worker_pids'] = [pid for pid, p in result['observed'].items() if Path(p) == exe]
        require(result['lifetime_children'] == len(result['observed']), f'unidentified transient process: {result}')
        require(result['peak_workers'] == len(result['worker_pids']) == expected,
                f'worker count mismatch, expected {expected}: {result}')
        require(all(Path(p) in (exe, conhost) for p in result['observed'].values()), 'unexpected child executable')
        require(result['active_after_exit'] == result['job_terminations'] == 0, 'unreaped or terminated processes')
        return result

    try:
        help_text = launch('--help')['output']
        require('kestrel probe' in help_text, 'missing probe help')
        supports_server = '--server CONTEXT' in help_text
        report['server_probe'] = 'pending' if supports_server else 'skipped (older CLI)'
        launch('init', 'profiles')
        launch('apply', 'profiles')
        modes = [('both', 2), ('fps', 1), ('keys', 1), ('off', 0)]
        for mode, count in modes:
            launch('displays', 'profiles', mode)
            status = launch('displays', 'profiles')
            require(f'Displays: {mode}' in status['output'], 'selection did not persist')
            if mode == 'both' and supports_server:
                # Both local displays are enabled, so only policy should block this run.
                denied = run / 'denied.bmp'
                before = profile_snapshot(run / 'profiles')
                result = launch('probe', 'profiles', denied.name, '--server', 'hypixel',
                                refusal='kestrel: hypixel')
                require('Optional displays are disabled.' in result['output'], 'missing policy warning')
                require(result['lifetime_children'] == 0, 'denied probe started a child process')
                require(not os.path.lexists(denied), 'denied probe produced an image')
                require(profile_snapshot(run / 'profiles') == before, 'denied probe changed the profile')
                report['server_probe'] = 'passed'
            bmp = run / f'{mode}.bmp'
            result = launch('probe', 'profiles', bmp.name, expected=count,
                            refusal='all displays are disabled' if mode == 'off' else None)
            if mode == 'off':
                require(not bmp.exists(), 'disabled probe produced an image')
                continue
            expected_size = 54 + 640 * 180 * 3
            require(package_dev.local_stat(bmp).st_size == expected_size, 'unexpected BMP size')
            with bmp.open('rb') as source:
                data = source.read(expected_size + 1)
            require(len(data) == expected_size and data[:2] == b'BM'
                    and struct.unpack_from('<iiHH', data, 18) == (640, 180, 1, 24), 'unexpected BMP')
            pixels = memoryview(data)[54:]
            colors = Counter(zip(pixels[::3], pixels[1::3], pixels[2::3]))
            result['red_fps_pixels'] = colors[(0, 0, 255)]
            result['green_key_pixels'] = colors[(0, 255, 0)]
            result['bmp_sha256'] = hashlib.sha256(data).hexdigest()
            require(bool(result['red_fps_pixels']) == (mode in ('fps', 'both')), 'FPS visibility mismatch')
            require(bool(result['green_key_pixels']) == (mode in ('keys', 'both')), 'keys visibility mismatch')
        report['passed'] = True
    finally:
        with (run / 'report.json').open('x', encoding='utf8') as log:
            json.dump(report, log, indent=2)
    print('PASS', run / 'report.json')


if __name__ == '__main__':
    main()
