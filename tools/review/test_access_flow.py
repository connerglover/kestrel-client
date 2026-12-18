"""Check keyboard and pointer access in the offline launcher or a standalone preview."""
import argparse
import re
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def worlds(page, nav):
    main = route(page, "home")
    shortcut = button(nav, "Worlds")
    search = main.get_by_role("searchbox", name="Search worlds")
    play = button(main, "Play Pine Ridge")
    key = page.keyboard.press

    def entered(value):
        route(page, "worlds")
        expect(search).to_be_focused()
        expect(search).to_be_in_viewport(ratio=1)
        expect(search).to_have_value(value)

    shortcut.click()
    entered("")
    page.keyboard.type("Pine")
    expect(play).to_be_visible()
    button(main, "Back").click()
    route(page, "home")
    expect(shortcut).to_be_focused()

    # The misspelling must suggest an actionable destination.
    key("Control+k")
    query = page.get_by_role("combobox", name="Search pages and actions")
    expect(query).to_be_focused()
    page.keyboard.type("Wrolds")
    hints = page.get_by_role("group", name="Did you mean?")
    suggestion = hints.get_by_role("option", name="Worlds", exact=True)
    expect(suggestion).to_have_attribute("aria-selected", "true")
    expect(suggestion).to_be_in_viewport(ratio=1)
    key("Enter")
    entered("Pine")
    page.keyboard.type("Ridge")
    expect(search).to_have_value("Ridge")
    expect(play).to_be_visible()
    button(main, "Back").click()
    route(page, "home")
    shortcut.click()
    entered("Ridge")
    key("End")
    page.keyboard.type("!")
    expect(search).to_have_value("Ridge!")
    key("Escape")
    entered("")
    key("Escape")
    route(page, "home")
    expect(shortcut).to_be_focused()


def drawer(page, nav, toggle):
    key = page.keyboard.press
    settings = button(nav, "Settings")
    customize = button(page.get_by_role("banner"), "Customize")
    # Take the point before the overlay makes controls underneath inert.
    rect = customize.bounding_box()
    assert rect is not None

    def open_drawer():
        key("Enter")
        expect(toggle).to_have_attribute("aria-expanded", "true")
        expect(settings).to_be_focused()
        expect(settings).to_be_in_viewport(ratio=1)

    def dismissed():
        route(page, "settings")
        expect(toggle).to_have_attribute("aria-expanded", "false")
        expect(toggle).to_be_focused()
        expect(page.get_by_role("dialog")).to_have_count(0)

    open_drawer()
    key("Control+k")
    expect(page.get_by_role("combobox", name="Search pages and actions")).to_be_hidden()
    expect(settings).to_be_focused()
    # Cross both ends without relying on any particular ordering of links.
    count = nav.locator("button:enabled:visible").count()
    focused = nav.locator("button:focus")
    for direction in ("Tab", "Shift+Tab"):
        visited = set()
        for _ in range(count):
            key(direction)
            expect(focused).to_be_in_viewport()
            visited.add(focused.get_attribute("aria-label"))
        assert len(visited) == count, f"{direction} skipped drawer controls: {visited}"
        expect(settings).to_be_focused()
    key("Escape")
    dismissed()
    open_drawer()
    button(nav, "Close sidebar").click()
    dismissed()
    open_drawer()
    page.mouse.click(rect["x"] + rect["width"] / 2, rect["y"] + rect["height"] / 2)
    dismissed()
    # A fresh, deliberate click must still reach the restored toolbar.
    customize.click()
    dialog = page.get_by_role("dialog", name="Customize")
    expect(dialog).to_be_visible()
    key("Escape")
    expect(dialog).to_be_hidden()
    expect(customize).to_be_focused()


def wide_sidebar(page, toggle):
    main = route(page, "settings")
    compact = main.get_by_role("switch", name=re.compile(r"^Compact sidebar\b"))

    def check(collapsed):
        expect(compact).to_be_checked(checked=collapsed)
        expect(toggle).to_have_attribute("aria-expanded", "false" if collapsed else "true")
        expect(page.locator("html")).to_have_attribute("data-rail", "compact" if collapsed else "open")

    check(False)
    page.keyboard.press("Enter")
    expect(toggle).to_be_focused()
    check(True)
    compact.click()
    check(False)
    compact.click()
    check(True)
    button(page.get_by_role("navigation", name="Launcher"), "Home").click()
    page.reload()
    button(page.get_by_role("navigation", name="Launcher"), "Settings").click()
    check(True)
    toggle.click()
    check(False)


def exercise(page):
    nav = page.get_by_role("navigation", name="Launcher")
    worlds(page, nav)
    button(nav, "Settings").click()
    main = route(page, "settings")
    expect(main.get_by_role("searchbox", name="Find a setting")).to_be_focused()
    toggle = page.locator("#ws-collapse")
    for _ in range(12):
        if toggle.evaluate("el => el === document.activeElement"):
            break
        page.keyboard.press("Shift+Tab")
    expect(toggle).to_be_focused()
    if page.viewport_size["width"] == 720:
        drawer(page, nav, toggle)
    else:
        wide_sidebar(page, toggle)


def run(browser, path, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    url = path.as_uri()
    errors = []

    def request(req):
        if req.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.append("Unexpected network request")
        if path != SOURCE and req.url.startswith("file:") and urldefrag(req.url).url != url:
            errors.append("Standalone preview requested another file")

    page.on("request", request)
    page.on("websocket", lambda _: errors.append("Unexpected WebSocket"))
    page.on("pageerror", lambda error: errors.append(str(error)[:220]))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url)
        exercise(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed keyboard navigation, sidebar, Worlds focus and typo recovery")
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, nargs="?", default=SOURCE)
    path = parser.parse_args().path.resolve(strict=True)
    digest = sha256(path.read_bytes()).hexdigest() if path != SOURCE else None
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chromium", headless=True)
        try:
            for size in ((1280, 800), (720, 480)):
                run(browser, path, *size)
        finally:
            browser.close()
    if digest:
        if sha256(path.read_bytes()).hexdigest() != digest:
            raise AssertionError("Export changed during the test. Rerun on a stable file.")
        print(f"Standalone SHA-256 {digest}")


if __name__ == "__main__":
    main()
