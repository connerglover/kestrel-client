"""Run a real native Studio session in an isolated headless test display."""
from base64 import b64encode
from contextlib import contextmanager
from pathlib import Path
import os
import subprocess

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
DISPLAY = Path(__file__).with_name("display.html").as_uri()


def ready(page):
    page.wait_for_timeout(75)
    page.locator("canvas[data-ready]").wait_for(timeout=15000)


@contextmanager
def session(trace, width=1320, height=790):
    """Use only Playwright mouse, keyboard, reload, resize and screenshots."""
    name = 'review.exe' if os.name == 'nt' else 'review'
    app = ROOT / 'target' / 'debug' / 'examples' / name
    with subprocess.Popen([app], cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        def frame(source, lines):
            if source["frame"].url != DISPLAY or not 0 < len(lines) <= 4096:
                raise ValueError("Unexpected review input")
            for line in lines:
                if len(line) > 100 or not line.isprintable() or line.split()[0] not in {
                    "size", "pointer", "key", "open", "focus"
                }:
                    raise ValueError("Bad display input")
            proc.stdin.write(('\n'.join(lines)+'\nframe\n').encode('ascii'))
            proc.stdin.flush()
            size = int.from_bytes(proc.stdout.read(4), 'little')
            if not 0 < size <= 24*1024*1024:
                raise RuntimeError("Native frame unavailable")
            data = proc.stdout.read(size)
            if len(data) != size:
                raise RuntimeError("Incomplete native frame")
            return b64encode(data).decode('ascii')

        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(channel='chromium', headless=True)
                ctx = browser.new_context(offline=True, viewport=dict(width=width,height=height))
                page = ctx.new_page()
                page.expose_binding("nativeFrame",frame)
                ctx.tracing.start(screenshots=True,snapshots=True,sources=False)
                try:
                    page.goto(DISPLAY)
                    ready(page)
                    yield page
                finally:
                    ctx.tracing.stop(path=trace)
                    browser.close()
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.terminate()
