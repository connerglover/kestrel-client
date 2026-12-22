"""Open the local dashboard on explicit request. Windows only. See brief §2.6."""

import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time
import traceback


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "out" / "dashboard"
PAGE = HERE / "index.html"
SYSTEM = {"arrow": 32512, "text": 32513, "wait": 32514, "hand": 32649,
          "busy": 32650, "horizontal": 32644, "vertical": 32645}
CURSOR_SHOWING, DI_NORMAL, SPI_SETCURSORS = 1, 3, 0x0057


class CursorInfo(c.Structure):
    _fields_ = [("size", w.DWORD), ("flags", w.DWORD),
                ("cursor", w.HANDLE), ("point", w.POINT)]


def checked(value):
    if not value:
        raise c.WinError(c.get_last_error())
    return value


class PointerGuard:
    """Test actual RGB changes offscreen. No desktop DC or input synthesis."""

    def __init__(self):
        user = c.WinDLL("user32", use_last_error=True)
        gdi = c.WinDLL("gdi32", use_last_error=True)
        ptr, integer, boolean = c.c_void_p, c.c_int, w.BOOL

        def bind(lib, name, result, *args):
            fn = getattr(lib, name)
            fn.restype, fn.argtypes = result, args
            return fn

        self.load = bind(user, "LoadCursorW", ptr, ptr, ptr)
        self.get = bind(user, "GetCursorInfo", boolean, c.POINTER(CursorInfo))
        self.reload = bind(user, "SystemParametersInfoW", boolean, w.UINT, w.UINT, ptr, w.UINT)
        self.draw = bind(user, "DrawIconEx", boolean, ptr, integer, integer, ptr,
                         integer, integer, w.UINT, ptr, w.UINT)
        self.create_dc = bind(gdi, "CreateCompatibleDC", ptr, ptr)
        self.create_bitmap = bind(gdi, "CreateDIBSection", ptr, ptr, ptr,
                                  w.UINT, c.POINTER(ptr), ptr, w.DWORD)
        self.select = bind(gdi, "SelectObject", ptr, ptr, ptr)
        self.delete_bitmap = bind(gdi, "DeleteObject", boolean, ptr)
        self.delete_dc = bind(gdi, "DeleteDC", boolean, ptr)
        self.flush = bind(gdi, "GdiFlush", boolean)

    def sample(self):
        size = 256
        header = c.create_string_buffer(struct.pack(
            "<IiiHHIIiiII", 40, size, -size, 1, 32, 0, 0, 0, 0, 0, 0))
        bits = c.c_void_p()
        dc = checked(self.create_dc(None))
        bitmap = original = None
        try:
            bitmap = checked(self.create_bitmap(dc, header, 0, c.byref(bits), None, 0))
            checked(bits.value)
            original = checked(self.select(dc, bitmap))

            def visible(handle):
                changed = False
                for background in (0, 255):
                    checked(self.flush())
                    c.memset(bits, background, size * size * 4)
                    checked(self.draw(dc, 0, 0, handle, size, size, 0, None, DI_NORMAL))
                    checked(self.flush())
                    pixels = c.string_at(bits, size * size * 4)
                    plane = bytes([background]) * (size * size)
                    # Alpha changes alone do not prove a visible pointer.
                    changed |= any(pixels[i::4] != plane for i in range(3))
                return changed

            blank = {name for name, ident in SYSTEM.items()
                     if not visible(checked(self.load(None, ident)))}
            info = CursorInfo(size=c.sizeof(CursorInfo))
            checked(self.get(c.byref(info)))
            showing = info.flags == CURSOR_SHOWING and info.cursor and visible(info.cursor)
            return blank, bool(showing)
        finally:
            if original:
                self.select(dc, original)
            if bitmap:
                self.delete_bitmap(bitmap)
            self.delete_dc(dc)

    def verify(self):
        blank, showing = self.sample()
        if blank or not showing:
            time.sleep(0.15)
            again, showing = self.sample()
            if blank & again:
                # Never reset a scheme for a hidden or application-specific cursor.
                print("Blank system cursors confirmed:", sorted(blank & again),
                      file=sys.stderr, flush=True)
                checked(self.reload(SPI_SETCURSORS, 0, None, 0))
                time.sleep(0.2)
                again, showing = self.sample()
            if again or not showing:
                raise RuntimeError("Cursor visibility could not be verified")


def supervise():
    """Independent process. Guard only the launch, then wait for profile cleanup."""
    from playwright.sync_api import sync_playwright
    from refresh import main as refresh_dashboard

    def revisions():
        inputs = [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock', ROOT / 'TODO.md',
                  ROOT / 'docs/matrix.md', HERE / 'agents.json', HERE / 'renders/report.json',
                  ROOT / 'prototypes/identity.html']
        inputs.extend(HERE / 'reviews' / (name + '.json') for name in ('basic', 'medium', 'expert'))
        return tuple(f.stat().st_mtime_ns if f.is_file() else None for f in inputs)

    watched = revisions()

    with sync_playwright() as api:
        browser = Path(api.chromium.executable_path).resolve(strict=True)
    guard = PointerGuard()
    with tempfile.TemporaryDirectory(dir=OUT, prefix="panel-") as profile:
        command = [
            str(browser), "--app=" + PAGE.resolve(strict=True).as_uri(),
            "--user-data-dir=" + profile, "--no-first-run", "--no-default-browser-check",
            "--disable-background-networking", "--disable-background-mode",
            "--disable-component-update", "--disable-sync", "--disable-extensions",
            "--disable-breakpad", "--disable-domain-reliability",
            "--host-resolver-rules=MAP * ~NOTFOUND", "--proxy-server=http://127.0.0.1:0",
            "--proxy-bypass-list=<-loopback>", "--disable-quic", "--metrics-recording-only",
        ]
        process = None
        try:
            guard.verify()
            print("ready", flush=True)
            if sys.stdin.readline().strip() != "open":
                return
            guard.verify()
            process = subprocess.Popen(command, cwd=ROOT, stdin=subprocess.DEVNULL,
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            for delay in (0.2, 0.8, 2.0):
                time.sleep(delay)
                guard.verify()
                if process.poll() is not None:
                    raise RuntimeError(f"Chromium exited during launch ({process.returncode})")
            guard.verify()
            print(f"Started Chromium PID {process.pid}. Cursor pixel checks passed.", flush=True)
        except BaseException:
            traceback.print_exc()
            try:
                guard.verify()
            finally:
                # Report errors before waiting for a user-owned window to close.
                # Parent cancellation may already have closed this pipe.
                try:
                    print("failed", flush=True)
                except OSError:
                    pass
            raise
        finally:
            # No cursor monitoring during normal use. Only wait for profile cleanup.
            if process is not None:
                while process.poll() is None:
                    time.sleep(5)
                    try:
                        changed = revisions()
                        if watched != changed:
                            refresh_dashboard(quiet=True)
                            watched = changed
                    except (ValueError, OSError, KeyError, TypeError, IndexError):
                        # Keep the last good snapshot while a producer replaces a file.
                        continue


def open_panel():
    if OUT.resolve() != OUT or PAGE.resolve() != PAGE:
        raise RuntimeError("Refusing redirected dashboard paths")
    subprocess.run([sys.executable, str(HERE / "refresh.py")], cwd=ROOT, check=True)
    if not PAGE.is_file() or not (OUT / "state.js").is_file():
        raise RuntimeError("Dashboard page or generated state is missing")
    guard = PointerGuard()
    guard.verify()
    with tempfile.NamedTemporaryFile(dir=OUT, prefix="guard-", suffix=".log", delete=False) as log:
        worker = subprocess.Popen(
            [sys.executable, str(Path(__file__).resolve()), "--supervise"],
            cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log,
            text=True, creationflags=subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW,
        )
    try:
        if worker.stdout.readline().strip() != "ready":
            raise RuntimeError(f"Dashboard preflight failed. See {log.name}")
        worker.stdin.write("open\n")
        worker.stdin.close()
        result = worker.stdout.readline().strip()
        if not result.startswith("Started Chromium PID "):
            raise RuntimeError(f"Dashboard launch could not be verified. See {log.name}")
    finally:
        try:
            worker.stdin.close()
            worker.stdout.close()
        finally:
            guard.verify()
    print(result)


if __name__ == "__main__":
    if sys.platform != "win32":
        raise SystemExit("Windows cursor protection required")
    if sys.argv[1:] == ["--supervise"]:
        supervise()
    elif len(sys.argv) == 1:
        open_panel()
    else:
        raise SystemExit("Usage: python tools/dashboard/open_panel.py")
