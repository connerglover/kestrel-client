"""Test the connected HUD editor from Home in an isolated offline browser."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def open_editor(page, profile, keyboard_entry=False):
    home = route(page, "home")
    expect(home.get_by_role("combobox", name="Play profile")).to_have_value(profile)
    pin = button(page.get_by_role("navigation", name="Launcher"), "HUD editor")
    if pin.is_visible():
        if keyboard_entry:
            page.keyboard.press("Tab")
            expect(pin).to_be_focused()
            page.keyboard.press("Enter")
        else:
            pin.click()
        caller = pin
    else:
        # The compact launcher omits pinned shortcuts.
        page.keyboard.press("Control+k")
        query = page.get_by_role("combobox", name="Search pages and actions")
        expect(query).to_be_focused()
        query.fill("HUD editor")
        page.keyboard.press("Enter")
        caller = page.locator("#ws-search")
    route(page, "hud")
    editor = page.frame_locator("#kh-frame")
    expect(editor.locator("body")).to_have_js_property("inert", False)
    expect(editor.locator("#profile")).to_have_value(profile)
    expect(editor.locator("#done")).to_be_in_viewport()
    return editor, caller


def finish(page, action, caller):
    action.click()
    route(page, "home")
    expect(caller).to_be_focused()
    expect(caller).to_be_in_viewport(ratio=1)


def position(layer):
    expect(layer).to_be_in_viewport(ratio=1)
    box = layer.bounding_box()
    return box["x"], box["y"]


def set_visibility(editor, visible):
    if not editor.locator("#profile").is_visible():
        editor.locator("#toggle-layers").click()
    toggle = editor.get_by_title("Toggle FPS", exact=True)
    expect(toggle).to_have_attribute("aria-pressed", str(not visible).lower())
    toggle.click()
    expect(toggle).to_have_attribute("aria-pressed", str(visible).lower())
    expect(editor.locator("#fps")).to_be_visible(visible=visible)


def discard_invalid_opacity(page, editor):
    if not editor.locator("#code").is_visible():
        editor.locator("#toggle-inspector").click()
    editor.locator("#code").click()
    source = editor.get_by_role("textbox", name="KSS source")
    expect(source).to_be_focused()
    before = source.input_value()
    # Replacing the entire document would miss the valid intermediate "1".
    line = before[:before.index("opacity: 0.92;")].count("\n")
    page.keyboard.press("Control+Home")
    for _ in range(line):
        page.keyboard.press("ArrowDown")
    page.keyboard.press("End")
    page.keyboard.press("ArrowLeft")
    for _ in "0.92":
        page.keyboard.press("Shift+ArrowLeft")
    source.press_sequentially("1.2")
    expect(source).to_have_value(before.replace("opacity: 0.92;", "opacity: 1.2;"))
    expect(editor.locator("#done")).to_be_disabled()
    page.keyboard.press("Escape")
    expect(source).to_have_value(before)
    expect(editor.locator("#done")).to_be_enabled()
    editor.locator("#visual").click()
    expect(editor.locator("#opacity")).to_have_value("92")
    expect(editor.locator("#fps span:first-child")).to_have_css("opacity", "0.92")


def exercise_editor(page):
    editor, caller = open_editor(page, "Competitive", keyboard_entry=True)
    fps = editor.locator("#fps")
    keys = editor.locator("#keystrokes")
    preview = editor.locator("#preview")
    resume = editor.locator("#resume")
    expect(keys).to_be_focused()
    page.keyboard.press("ShiftRight")
    expect(resume).to_be_focused()
    page.keyboard.press("Escape")
    expect(keys).to_be_focused()
    start_x, start_y = position(fps)
    keys_start = position(keys)
    # Navigating to a layer and choosing one for edits are separate actions.
    title = editor.locator("#title")
    page.keyboard.press("Shift+Tab")
    expect(fps).to_be_focused()
    expect(title).to_contain_text("Keystrokes")
    page.keyboard.press("Space")
    expect(title).to_contain_text("FPS counter")
    page.keyboard.press("Tab")
    expect(keys).to_be_focused()
    expect(title).to_contain_text("FPS counter")
    page.keyboard.press("Shift+Tab")
    page.keyboard.press("Enter")
    expect(editor.locator("#x")).to_be_focused()
    fps.click()
    expect(fps).to_be_focused()
    page.keyboard.press("Shift+ArrowRight")
    page.keyboard.press("ArrowDown")
    moved = (start_x + 10, start_y + 1)
    assert position(fps) == moved
    assert position(keys) == keys_start
    page.keyboard.press("Control+z")
    assert position(fps) == (start_x + 10, start_y)
    page.keyboard.press("Control+y")
    assert position(fps) == moved

    # At compact size Appearance can displace the editing shortcut strip.
    # Its Preview replacement must be focusable as soon as Shift is released.
    moved = (310, 104)
    editor.locator("#x").fill(str(moved[0]))
    editor.locator("#y").fill(str(moved[1]))
    fps.click()
    expect(fps).to_be_focused()
    expect(editor.locator("#x")).to_be_in_viewport()
    assert position(fps) == moved
    page.keyboard.press("ShiftRight")
    assert resume.evaluate("el => el === document.activeElement"), "Preview lost keyboard focus"
    expect(resume).to_be_in_viewport(ratio=1)
    page.keyboard.press("Enter")
    expect(resume).to_be_hidden()
    expect(fps).to_be_focused()
    expect(editor.locator("#x")).to_be_in_viewport()
    assert position(fps) == moved
    discard_invalid_opacity(page, editor)

    themes = editor.locator("#themes")
    themes.click()
    expect(editor.get_by_role("dialog")).to_be_visible()
    page.keyboard.press("Escape")
    expect(editor.get_by_role("dialog")).to_be_hidden()
    expect(themes).to_be_focused()
    set_visibility(editor, False)
    preview.click()
    expect(fps).to_be_hidden()
    expect(keys).to_be_visible()
    expect(resume).to_be_focused()
    page.keyboard.press("Escape")
    expect(resume).to_be_hidden()
    expect(preview).to_be_focused()
    expect(fps).to_be_hidden()
    finish(page, editor.locator("#done"), caller)

    # Keep the FPS layer hidden across a reload and a trip to another profile.
    page.reload()
    picker = route(page, "home").get_by_role("combobox", name="Play profile")
    expect(picker).to_have_value("Competitive")
    picker.select_option("Minimal")
    editor, caller = open_editor(page, "Minimal")
    assert position(fps) == (start_x, start_y)
    expect(keys).to_be_hidden()
    finish(page, editor.locator("#done"), caller)
    picker.select_option("Competitive")
    editor, caller = open_editor(page, "Competitive")
    expect(fps).to_be_hidden()
    set_visibility(editor, True)
    assert position(fps) == moved
    assert position(keys) == keys_start
    finish(page, editor.locator("#done"), caller)
    editor, caller = open_editor(page, "Competitive")
    assert position(fps) == moved
    preview.click()
    expect(fps).to_have_css("opacity", "0.92")
    finish(page, editor.locator("#finishPreview"), caller)


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, service_workers="block", reduced_motion="reduce",
                            viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    url = path.as_uri()
    errors = []

    def check_request(request):
        if request.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.append("Unexpected network request")
        if path != SOURCE and request.url.startswith("file:") and urldefrag(request.url).url != url:
            errors.append("Standalone preview requested another file")

    page.on("request", check_request)
    page.on("websocket", lambda _: errors.append("Unexpected WebSocket"))
    page.on("pageerror", lambda error: errors.append(str(error)[:220]))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url)
        exercise_editor(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed HUD focus, nudges, undo, redo, KSS discard, visibility, preview and profile isolation")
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
