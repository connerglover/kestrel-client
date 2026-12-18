"""Exercise the Settings task card in a fresh offline launcher or single-file preview."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def exercise(page, compact):
    launcher = page.get_by_role("navigation", name="Launcher")
    main = page.get_by_role("main")
    search = main.get_by_role("searchbox", name="Find a setting")
    scope = main.get_by_text("Shared across all profiles in this preview")
    after_launch = main.get_by_role("combobox", name="After launch")
    master = main.get_by_role("slider", name="Master volume")
    percent = main.get_by_role("spinbutton", name="Master volume percent")
    jump = button(main, "Rebind Jump, Space")
    custom = button(main, "Rebind Sneak, L")
    categories = main.get_by_role("toolbar", name="Settings categories")
    audio = button(categories, "Audio")
    packs = button(categories, "Resource packs")
    cloudline = button(main, "Move Cloudline up")
    dialog = page.get_by_role("dialog")
    retry = button(dialog, "Try another key")
    swap = button(dialog, "Swap bindings")
    key = page.keyboard.press

    def open_settings():
        button(launcher, "Settings").click()
        route(page, "settings")
        expect(search).to_be_focused()

    def find(term, target):
        search.fill(term)
        search.press("Enter")
        expect(target).to_be_focused()
        expect(target).to_be_in_viewport()

    def check_volume():
        expect(master).to_have_value("37")
        expect(percent).to_have_value("37")

    def check_priority():
        expect(cloudline).to_be_enabled()
        expect(button(main, "Move Cloudline down")).to_be_disabled()
        expect(button(main, "Move Field notes up")).to_be_disabled()
        expect(button(main, "Move Field notes down")).to_be_enabled()

    def set_volume():
        find("Master volume", master)
        expect(main.locator(".ks-title")).to_be_in_viewport(ratio=1)
        expect(master).to_have_value("65")
        key("Tab")
        expect(percent).to_be_focused()
        percent.fill("37")
        key("Enter")
        expect(master).to_be_focused()
        check_volume()

    def move_pack():
        packs.click()
        route(page, "packs")
        button(main, "Move Cloudline down").click()
        expect(cloudline).to_be_focused()
        expect(cloudline).to_be_in_viewport()
        check_priority()

    def conflict():
        expect(jump).to_be_focused()
        key("Enter")
        key("w")
        expect(dialog).to_contain_text("Forward")
        expect(swap).to_be_visible()
        expect(retry).to_be_focused()

    def check_original_keys():
        expect(dialog).to_be_hidden()
        expect(jump).to_be_focused()
        expect(button(main, "Rebind Forward, W")).to_be_visible()
        expect(custom).to_be_visible()

    open_settings()
    page.keyboard.type("missing-preference")
    key("Enter")
    expect(main.get_by_role("status")).to_contain_text("No matching settings")
    expect(search).to_be_focused()
    key("Escape")
    expect(search).to_have_value("")
    expect(search).to_be_focused()
    page.keyboard.type("Jump")
    key("Tab")
    expect(main.locator("#ks-results button:focus")).to_contain_text("Jump")
    key("Escape")
    route(page, "settings")
    expect(search).to_have_value("")
    expect(search).to_be_focused()
    expect(after_launch).to_be_visible()
    find("After launch", after_launch)
    expect(scope).to_be_visible()
    after_launch.select_option(label="Stay open")
    expect(after_launch).to_have_value("Stay open")
    for action in ((set_volume, move_pack) if compact else (move_pack, set_volume)):
        action()

    # Preserve another customization while canceling a conflict and
    # restoring only the mistaken Jump binding.
    find("Sneak", button(main, "Rebind Sneak, Shift"))
    key("Enter")
    key("l")
    expect(custom).to_be_focused()
    find("Jump", jump)
    conflict()
    key("Escape")
    check_original_keys()

    # R3 captured Enter as the new binding while the conflict was displayed.
    conflict()
    key("Enter")
    expect(dialog).to_be_visible()
    expect(swap).to_be_hidden()
    key("Escape")
    check_original_keys()
    conflict()
    key("Enter")
    expect(dialog).to_be_visible()
    key("j")
    expect(button(main, "Rebind Jump, J")).to_be_focused()
    key("Shift+Tab")
    expect(button(main, "Restore Jump to Space")).to_be_focused()
    key("Enter")
    check_original_keys()

    conflict()
    swap.click()
    expect(button(main, "Rebind Jump, W")).to_be_focused()
    expect(button(main, "Rebind Forward, Space")).to_be_visible()
    button(main, "Restore Jump to Space").click()
    expect(dialog).to_contain_text("Forward")
    swap.click()
    check_original_keys()

    # Expert round 2 took 13 reverse Tabs here and then dropped focus.
    expect(audio).to_have_attribute("aria-keyshortcuts", "Alt+4")
    key("Alt+4")
    route(page, "audio")
    expect(audio).to_be_focused()
    expect(audio).to_be_in_viewport(ratio=1)
    expect(audio).to_have_attribute("aria-current", "page")
    key("Tab")
    expect(main.locator("#ks-body section :focus")).to_have_count(1)
    key("Shift+Tab")
    expect(audio).to_be_focused()
    check_volume()
    key("End")
    expect(button(categories, "Profiler")).to_be_focused()
    key("ArrowLeft")
    expect(packs).to_be_focused()
    expect(audio).to_have_attribute("aria-current", "page")
    key("Enter")
    route(page, "packs")
    expect(packs).to_be_focused()
    expect(packs).to_have_attribute("aria-current", "page")
    check_priority()

    # Both search entry points should show the same focused control without
    # cutting off the heading or input when the destination is near the top.
    global_search = page.get_by_role("combobox", name="Search pages and actions")
    for pointer in (False, True):
        key("Alt+6")
        key("Control+k")
        expect(global_search).to_be_focused()
        global_search.fill("Master volume")
        if pointer:
            page.get_by_role("option", name="Master volume", exact=True).click()
        else:
            key("Enter")
        expect(master).to_be_focused()
        expect(main.locator(".ks-title")).to_be_in_viewport(ratio=1)
        expect(master).to_be_in_viewport(ratio=1)
        check_volume()

    # Reopen under another profile to verify the displayed scope.
    key("Escape")
    route(page, "home")
    expect(button(launcher, "Settings")).to_be_focused()
    expect(button(launcher, "Settings")).to_be_in_viewport()
    profile = main.get_by_role("combobox", name="Play profile")
    profile.select_option(label="Minimal")
    page.reload()
    expect(profile).to_have_value("Minimal")
    open_settings()
    expect(scope).to_be_visible()
    expect(after_launch).to_have_value("Stay open")
    find("Master volume", master)
    check_volume()
    packs.click()
    check_priority()
    find("Jump", jump)
    expect(custom).to_be_visible()
    button(main, "Restore Sneak to Shift").click()
    expect(button(main, "Rebind Sneak, Shift")).to_be_focused()
    expect(jump).to_be_visible()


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
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url)
        exercise(page, width == 720)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed Settings search, navigation, bindings, volume, packs and reload")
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
            raise AssertionError("Export changed during the test.")
        print(f"Standalone SHA-256 {digest}")


if __name__ == "__main__":
    main()
