"""Exercise the offline title menu from the launcher draft or its single-file export."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def focused(control):
    expect(control).to_be_focused()
    expect(control).to_be_in_viewport(ratio=1)


def round_trip(page):
    home = route(page, "home")
    profile = home.get_by_role("combobox", name="Play profile")
    expect(profile).to_have_value("Competitive")
    play = button(home, "Play")
    # The opening Enter must not also activate the newly focused shortcut.
    expect(page.locator("body")).to_be_focused()
    page.keyboard.press("Enter")
    title = route(page, "title")
    focused(button(title, "Singleplayer"))
    # Cancel a change, then leave via Escape. Clicking Back to launcher
    # would overwrite the remembered target and mask stale menu focus.
    customize = button(title, "Customize menu")
    customize.click()
    dialog = page.get_by_role("dialog", name="Customize menu")
    first = dialog.get_by_role("combobox", name="First shortcut")
    first.select_option(label="Multiplayer")
    expect(first).to_have_value("servers")
    page.keyboard.press("Escape")
    expect(dialog).to_be_hidden()
    focused(customize)
    page.keyboard.press("Escape")
    route(page, "home")
    focused(play)

    play.click()
    route(page, "title")
    focused(button(title, "Singleplayer"))
    picker = title.get_by_role("combobox", name="Play profile")
    page.keyboard.press("ArrowUp")
    focused(picker)
    expect(picker).to_have_value("Competitive")
    picker.select_option(label="Minimal")
    route(page, "title")
    focused(picker)
    expect(picker).to_have_value("Minimal")

    # Back retains the filter. Escape clears it before leaving the list.
    multiplayer = button(title, "Multiplayer")
    multiplayer.click()
    servers = route(page, "servers")
    search = servers.get_by_role("searchbox", name="Search servers")
    focused(search)
    page.keyboard.press("Enter")
    focused(button(servers, "Join Summit"))
    search.fill("no such server")
    page.keyboard.press("Enter")
    focused(search)
    search.fill("summit")
    expect(button(servers, "Join Summit")).to_be_visible()
    expect(button(servers, "Join Meadow")).to_be_hidden()
    page.keyboard.press("Enter")
    focused(button(servers, "Join Summit"))
    button(servers, "Back").click()
    route(page, "title")
    focused(multiplayer)
    expect(picker).to_have_value("Minimal")
    page.keyboard.press("Enter")
    route(page, "servers")
    focused(search)
    expect(search).to_have_value("summit")
    expect(button(servers, "Join Meadow")).to_be_hidden()
    search.fill("su")
    page.keyboard.press("Enter")
    focused(button(servers, "Join Summit"))
    page.keyboard.press("Enter")
    route(page, "world")
    page.keyboard.press("Escape")
    button(route(page, "pause"), "Disconnect").click()
    route(page, "servers")
    focused(search)
    expect(search).to_have_value("su")
    page.keyboard.type("m")
    expect(search).to_have_value("sum")
    page.keyboard.press("Escape")
    expect(search).to_have_value("")
    expect(button(servers, "Join Meadow")).to_be_visible()
    page.keyboard.press("Escape")
    route(page, "title")
    focused(multiplayer)

    page.keyboard.press("ArrowUp")
    focused(button(title, "Singleplayer"))
    page.keyboard.press("Enter")
    worlds = route(page, "worlds")
    focused(worlds.get_by_role("searchbox", name="Search worlds"))
    page.keyboard.type("Pine")
    page.keyboard.press("Enter")
    focused(button(worlds, "Play Pine Ridge"))
    page.keyboard.press("Enter")
    for action in ("Resume", "Save and quit to title"):
        scene = route(page, "world")
        expect(scene).to_be_focused()
        expect(scene.get_by_text("Pine Ridge", exact=True)).to_be_in_viewport()
        expect(scene.locator(".p-fps")).to_be_visible()
        expect(scene.locator(".p-keystrokes")).to_be_hidden()
        if action == "Resume":
            page.keyboard.press("ShiftRight")
            quick = route(page, "quick")
            keys = quick.locator('[data-play="toggle-keystrokes"]')
            expect(keys).to_have_attribute("aria-pressed", "true")
            expect(keys).to_contain_text("All profiles")
            expect(keys).to_have_accessible_description("Minimal · Hidden by layout. Use Edit HUD.")
            expect(quick.locator("#hud-fps")).to_have_text("Minimal · Shown on HUD")
            video = button(quick, "Video")
            before = video.bounding_box()
            edit = button(quick, "Edit HUD")
            edit.click()
            route(page, "hud")
            editor = page.frame_locator("#kh-frame")
            expect(editor.locator("body")).to_have_js_property("inert", False)
            editor.locator("#preview").click()
            editor.locator("#finishPreview").click()
            route(page, "quick")
            focused(edit)
            notice = quick.locator(".hud-confirm")
            expect(notice).to_have_text("HUD saved in this preview")
            assert notice.bounding_box()["y"] + notice.bounding_box()["height"] <= before["y"]
            assert video.bounding_box() == before
            page.keyboard.press("ShiftRight")
            focused(route(page, "world"))
        page.keyboard.press("Escape")
        pause = route(page, "pause")
        focused(button(pause, "Resume"))
        expect(pause.get_by_role("heading", name="Paused")).to_be_visible()
        expect(pause.locator(".p-caption")).to_contain_text("Pine Ridge")
        expect(pause.get_by_text("Minimal")).to_be_in_viewport()
        button(pause, action).click()

    route(page, "title")
    focused(button(title, "Singleplayer"))
    expect(picker).to_have_value("Minimal")
    button(title, "Singleplayer").click()
    search = route(page, "worlds").get_by_role("searchbox", name="Search worlds")
    focused(search)
    expect(search).to_have_value("Pine")
    page.keyboard.type("Ridge")
    expect(search).to_have_value("Ridge")
    page.keyboard.press("Escape")
    page.keyboard.press("Escape")
    route(page, "title")
    button(title, "Back to launcher").click()
    route(page, "home")
    focused(play)
    expect(profile).to_have_value("Minimal")
    expect(home.get_by_text("Frame rate only", exact=True)).to_be_visible()


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    url = path.as_uri()
    errors = []

    def check_request(request):
        if request.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.append("Unexpected network request")
        if path != SOURCE and request.url.startswith("file:") and urldefrag(request.url).url != url:
            errors.append("Single-file preview requested another file")

    page.on("request", check_request)
    page.on("pageerror", lambda error: errors.append(str(error)[:220]))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url)
        round_trip(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} title, profile, server filter, sample world, pause and launcher return passed")
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, nargs="?", default=SOURCE)
    path = parser.parse_args().path.resolve(strict=True)
    digest = sha256(path.read_bytes()).hexdigest() if path != SOURCE else None
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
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
