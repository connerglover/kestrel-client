"""Check sample pack priority, settings isolation and reload in the offline launcher."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


DESCRIPTIONS = {
    "Cloudline": "Sky textures · 32×",
    "Field notes": "Interface icons · 16×",
    "North slope": "Terrain · 64×",
}
FINAL_ORDER = ["North slope", "Cloudline", "Field notes"]


def check_order(main, names, focus):
    heading = main.get_by_role("heading", name="Active packs")
    section = main.locator("section").filter(has=main.page.get_by_role("heading", name="Active packs"))
    expect(section.locator(".ks-pack")).to_have_text(names)
    expect(heading).to_be_in_viewport(ratio=1)
    expect(section.get_by_text("Highest priority first")).to_be_in_viewport(ratio=1)
    expect(button(main, f"Move {names[0]} up")).to_be_disabled()
    expect(button(main, f"Move {names[-1]} down")).to_be_disabled()
    for index, name in enumerate(names):
        row = section.locator(".ks-row").nth(index)
        expect(row).to_be_in_viewport(ratio=1)
        expect(row.get_by_text(DESCRIPTIONS[name], exact=True)).to_be_in_viewport(ratio=1)
        expect(button(row, f"Disable {name}")).to_be_visible()
    expect(button(main, focus)).to_be_focused()
    expect(button(main, focus)).to_be_enabled()
    # A pointer-transparent notification can still cover a descriptor or button.
    notice = main.page.locator("#status")
    if notice.is_visible():
        a, b = section.bounding_box(), notice.bounding_box()
        if all(max(a[k], b[k]) < min(a[k] + a[size], b[k] + b[size])
               for k, size in (("x", "width"), ("y", "height"))):
            raise AssertionError(f"Notice {b} obscures the active pack section {a}")


def check_pack_header(main):
    # A partial header above the pinned categories looks like a broken search field.
    box = main.locator(".ks-title").bounding_box()
    top = main.bounding_box()["y"]
    assert box["y"] >= top or box["y"] + box["height"] <= top, box
    expect(main.get_by_role("toolbar", name="Settings categories")).to_be_in_viewport(ratio=1)


def reorder(page, main):
    # Reverse-tab from the bottom picker. In a compact viewport, merely
    # revealing the focused arrow used to leave the top pack name clipped.
    picker = main.get_by_role("combobox", name="Server resource packs")
    picker.click()
    page.keyboard.press("End")
    page.keyboard.press("Enter")
    expect(picker).to_have_value("Decline")
    up = button(main, "Move Field notes up")
    for _ in range(10):
        page.keyboard.press("Shift+Tab")
        if up.evaluate("el => el === document.activeElement"):
            break
    expect(up).to_be_focused()
    page.keyboard.press("Enter")
    check_order(main, ["Field notes", "Cloudline"], "Move Field notes down")
    page.keyboard.press("Enter")
    check_order(main, ["Cloudline", "Field notes"], "Move Field notes up")
    button(main, "Enable North slope").click()
    check_order(main, ["Cloudline", "Field notes", "North slope"], "Disable North slope")
    picker.focus()
    button(main, "Move North slope up").click()
    check_order(main, ["Cloudline", "North slope", "Field notes"], "Move North slope up")
    page.keyboard.press("Enter")
    check_order(main, FINAL_ORDER, "Move North slope down")

    # A transient notice for a previous action must not contradict the new
    # order, even for a moment. Check immediately instead of waiting it out.
    notice = page.locator("#status")
    expect(notice).to_have_text("North slope moved to priority 1 of 3")
    expect(notice).to_be_visible()
    button(main, "Disable North slope").click()
    expect(notice).to_have_text("North slope disabled", timeout=500)
    expect(notice).to_be_visible()
    enable = button(main, "Enable North slope")
    expect(enable).to_be_focused()
    expect(enable).to_be_in_viewport(ratio=1)
    check_pack_header(main)
    assert enable.bounding_box()["y"] + enable.bounding_box()["height"] < notice.bounding_box()["y"]
    page.keyboard.press("Enter")
    expect(notice).to_have_text("North slope enabled at priority 3 of 3", timeout=500)
    expect(notice).to_be_visible()
    check_order(main, ["Cloudline", "Field notes", "North slope"], "Disable North slope")
    button(main, "Move North slope up").click()
    page.keyboard.press("Enter")
    check_order(main, FINAL_ORDER, "Move North slope down")


def change_audio_and_restore_keys(page, main):
    button(main, "Audio").click()
    route(page, "audio")
    master = main.get_by_role("slider", name="Master volume", exact=True)
    level = main.get_by_role("spinbutton", name="Master volume percent")
    level.fill("37")
    level.press("Enter")
    expect(master).to_have_value("37")
    master.press("ArrowLeft")
    expect(level).to_have_value("36")

    button(main, "Controls").click()
    route(page, "controls")
    jump = button(main, "Rebind Jump, Space")
    jump.click()
    page.keyboard.press("g")
    expect(button(main, "Rebind Jump, G")).to_be_focused()
    reset = button(main, "Restore defaults")
    reset.click()
    button(page.get_by_role("dialog"), "Restore").click()
    expect(jump).to_be_visible()
    expect(reset).to_be_focused()


def verify_preferences(page):
    main = page.get_by_role("main")
    button(main, "Audio").click()
    expect(main.get_by_role("slider", name="Master volume", exact=True)).to_have_value("36")
    expect(main.get_by_role("spinbutton", name="Master volume percent")).to_have_value("36")
    button(main, "Controls").click()
    expect(button(main, "Rebind Jump, Space")).to_be_visible()
    button(main, "Resource packs").click()
    route(page, "packs")
    expect(main.locator(".ks-pack")).to_have_text(FINAL_ORDER)
    expect(main.get_by_role("combobox", name="Server resource packs")).to_have_value("Decline")


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    url = path.as_uri()
    errors = []

    def check_request(req):
        if req.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.append("Unexpected network request")
        if path != SOURCE and req.url.startswith("file:") and urldefrag(req.url).url != url:
            errors.append("Standalone preview requested another file")

    page.on("request", check_request)
    page.on("pageerror", lambda error: errors.append(str(error)[:220]))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url + "#packs")
        main = route(page, "packs")
        button(main, "Enable North slope").click()
        page.keyboard.press("Enter")
        expect(button(main, "Enable North slope")).to_be_focused()
        check_pack_header(main)
        page.goto(url + "#quick")
        page.reload()
        button(route(page, "quick"), "All settings").click()
        button(route(page, "settings"), "Resource packs").click()
        route(page, "packs")
        reorder(page, main)
        change_audio_and_restore_keys(page, main)
        verify_preferences(page)
        page.reload()
        button(route(page, "quick"), "All settings").click()
        verify_preferences(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed pack order, focus, Audio, key reset and reload")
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
                exercise(browser, path, *size)
        finally:
            browser.close()
    if digest:
        if sha256(path.read_bytes()).hexdigest() != digest:
            raise AssertionError("Export changed during the test. Rerun on a stable file.")
        print(f"Standalone SHA-256 {digest}")


if __name__ == "__main__":
    main()
