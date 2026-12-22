"""Only share snapshots of a synthetic local walkthrough, never the desktop."""
from contextlib import contextmanager
from pathlib import Path
from time import sleep
from playwright.sync_api import sync_playwright
from report import ROOT, ROLES, ELEMENTS

STAGE = (ROOT.parents[1] / "archive" / "prototypes" / "stage.html").as_uri()
MENUS = (ROOT.parent / "design" / "index.html").as_uri()
WORKSPACE = (ROOT.parents[1] / "archive" / "prototypes" / "workspace.html").as_uri()


def trace_path(role, element, revision, attempt=1):
    if (role not in ROLES or element not in ELEMENTS or type(revision) is not int
            or not 1 <= revision <= 10000 or type(attempt) is not int or not 1 <= attempt <= 99):
        raise ValueError("Invalid review or attempt")
    suffix = "" if attempt == 1 else f"-attempt{attempt}"
    return ROOT.parent / f"gui{revision}-{role}-{element}{suffix}.zip"


@contextmanager
def review(role, element, revision, *, attempt=1, workspace=False):
    trace = trace_path(role, element, revision, attempt)
    if trace.exists():
        raise FileExistsError(f"Preserve {trace.name}. Use another attempt on this same frozen draft.")
    with sync_playwright() as w:
        browser = w.chromium.launch(channel="chromium", headless=True)
        context = browser.new_context(offline=True, viewport={"width": 1280, "height": 800})
        context.tracing.start(screenshots=True, snapshots=True, sources=False)
        page = context.new_page()
        page.set_default_timeout(3500)
        try:
            page.goto((MENUS if element == "menus" else WORKSPACE if workspace else STAGE) + "#" + element)
            page.locator("#app > *").first.wait_for(state="attached")
            yield page
        finally:
            context.tracing.stop(path=trace)
            browser.close()


def frame(page, role):
    if role not in ROLES or page.url.split("#")[0] not in (STAGE, WORKSPACE, MENUS):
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
