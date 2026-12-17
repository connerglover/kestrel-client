"""Only share snapshots of a synthetic local walkthrough, never the desktop."""
from contextlib import contextmanager
from pathlib import Path
from time import sleep
from playwright.sync_api import sync_playwright
from report import ROOT, ROLES, ELEMENTS

STAGE = (ROOT.parents[1] / "prototypes" / "stage.html").as_uri()


@contextmanager
def review(role, element, revision):
    assert role in ROLES and element in ELEMENTS and isinstance(revision, int)
    trace = ROOT.parent / f"gui{revision}-{role}-{element}.zip"
    if trace.exists():
        raise FileExistsError(trace)
    with sync_playwright() as w:
        browser = w.chromium.launch(channel="chromium", headless=True)
        context = browser.new_context(offline=True, viewport={"width": 1280, "height": 800})
        context.tracing.start(screenshots=True, snapshots=True, sources=False)
        page = context.new_page()
        page.set_default_timeout(3500)
        try:
            page.goto(STAGE + "#" + element)
            yield page
        finally:
            context.tracing.stop(path=trace)
            browser.close()


def frame(page, role):
    if role not in ROLES or page.url.split("#")[0] != STAGE:
        raise ValueError("Use an isolated Kestrel review surface")
    ROOT.mkdir(exist_ok=True, parents=True)
    tmp = ROOT / (role + ".tmp")
    tmp.write_bytes(page.screenshot(type="jpeg", quality=68, scale="css"))
    # Windows can hold the image briefly while a dashboard tab reads it.
    # A skipped snapshot must never cancel the actual interaction trace.
    for attempt in range(6):
        try:
            tmp.replace(ROOT / (role + ".jpg"))
            return True
        except PermissionError:
            sleep(.025 * (attempt + 1))
    return False
