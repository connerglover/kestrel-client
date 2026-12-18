"""Check the Quick settings draft offline, from source or a standalone HTML export."""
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


def focused(control):
    expect(control).to_be_focused()
    expect(control).to_be_in_viewport(ratio=1)


def stable_recent(page, main):
    crosshair = main.get_by_role("button", name=re.compile(r"^Crosshair\b"))
    coords = main.get_by_role("button", name=re.compile(r"^Coordinates\b"))
    button(main, "All").click()
    crosshair.click()
    coords.click()
    button(main, "Recent").click()
    expect(crosshair).to_have_attribute("aria-pressed", "false")
    expect(coords).to_have_attribute("aria-pressed", "true")
    expect(crosshair).to_be_in_viewport(ratio=1)
    box = crosshair.bounding_box()
    if coords.bounding_box()["y"] >= box["y"]:
        raise AssertionError("The latest change should precede Crosshair in Recent")

    # Clicking a locator twice follows a moving target and misses accidental
    # activation of another setting when Recent reorders beneath the pointer.
    center = (box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    for state in ("true", "false"):
        page.mouse.click(*center)
        expect(crosshair).to_have_attribute("aria-pressed", state)
        expect(coords).to_have_attribute("aria-pressed", "true")
        focused(crosshair)

    button(main, "All").click()
    button(main, "Recent").click()
    if crosshair.bounding_box()["y"] >= coords.bounding_box()["y"]:
        raise AssertionError("Reopening Recent should refresh its order")


def disabled_fps_editor(page):
    main = route(page, "quick")
    button(main, "All").click()
    fps = main.get_by_role("button", name=re.compile(r"^FPS counter\b"))
    edit = button(main, "Edit HUD")
    editor = page.frame_locator("#kh-frame")
    keys = editor.locator("#keystrokes")
    notice = editor.locator("#hint .sample-state")

    def check_notice():
        expect(notice).to_have_text("Sample FPS · Off in Plugins")
        expect(notice).to_be_in_viewport(ratio=1)
        # A panel can cover the notice while it remains in the viewport.
        assert notice.evaluate("""el => {
            const r = el.getBoundingClientRect()
            return [0.05, 0.5, 0.95].every(x => el.contains(
                el.ownerDocument.elementFromPoint(r.left + r.width * x, r.top + r.height / 2)))
        }"""), "Appearance covers the disabled FPS notice"

    expect(fps).to_have_attribute("aria-pressed", "true")
    fps.click()
    for preview in (False, True):
        expect(fps).to_have_attribute("aria-pressed", "false")
        edit.click()
        route(page, "hud")
        focused(keys)
        check_notice()
        # Enter opens Appearance even on compact screens where it starts folded.
        page.keyboard.press("Enter")
        focused(editor.locator("#x"))
        keys.click()
        focused(keys)
        expect(editor.locator("#title")).to_contain_text("Keystrokes")
        expect(editor.locator("#visual")).to_be_in_viewport(ratio=1)
        check_notice()
        if preview:
            editor.locator("#preview").click()
            expect(editor.locator("#resume .preview-status")).to_contain_text("FPS counter off in Plugins")
            editor.locator("#finishPreview").click()
        else:
            editor.locator("#done").click()
        route(page, "quick")
        focused(edit)

    expect(fps).to_have_attribute("aria-pressed", "false")
    fps.click()
    expect(fps).to_have_attribute("aria-pressed", "true")
    edit.click()
    route(page, "hud")
    focused(keys)
    expect(notice).to_have_text("Sample FPS")
    editor.locator("#done").click()
    route(page, "quick")
    focused(edit)
    expect(fps).to_have_attribute("aria-pressed", "true")


def keep_favorites_end(page):
    main = route(page, "quick")
    for key in ("fps", "keystrokes", "coords", "crosshair", "fov", "volume"):
        star = main.locator(f'[data-play="star-{key}"]')
        if star.get_attribute("aria-pressed") != "true":
            star.click()
    button(main, "Favorites").click()
    volume = main.get_by_role("slider", name="Master volume", exact=True)
    volume.press("End")
    expect(volume).to_be_in_viewport(ratio=1)
    button(main, "Edit HUD").click()
    editor = page.frame_locator("#kh-frame")
    expect(editor.locator("body")).to_have_js_property("inert", False)
    if not editor.locator("#profile").is_visible():
        editor.locator("#toggle-layers").click()
    for title in ("Toggle FPS", "Toggle keystrokes"):
        editor.get_by_title(title, exact=True).click()
    page.keyboard.press("ShiftRight")
    editor.locator("#finishPreview").click()
    route(page, "quick")
    focused(button(main, "Edit HUD"))
    expect(main.locator("#hud-fps")).to_contain_text("Hidden by layout")
    expect(main.locator("#hud-keystrokes")).to_contain_text("Hidden by layout")
    expect(volume).to_be_in_viewport(ratio=1)
    expect(volume).to_have_value("100")


def round_trip(page):
    main = route(page, "quick")
    search = main.get_by_role("searchbox", name="Search quick settings")
    volume = main.get_by_role("slider", name="Master volume", exact=True)
    fov = main.get_by_role("slider", name="Field of view", exact=True)
    pin = button(main, "Favorite Master volume")
    recent = button(main, "Recent")
    favorites = button(main, "Favorites")
    all_settings = button(main, "All")
    press = page.keyboard.press

    def reopened():
        route(page, "quick")
        focused(search)
        expect(search).to_have_value("")
        expect(all_settings).to_have_attribute("aria-pressed", "true")

    reopened()
    help_tip = main.locator(".p-panel .sim-tip").first
    help_tip.hover()
    tooltip = page.locator("#tooltip")
    expect(tooltip).to_be_visible()
    hint = tooltip.bounding_box()
    panel = main.locator(".p-panel").bounding_box()
    assert 0 <= hint["x"] and hint["x"] + hint["width"] <= panel["x"]
    for layer in main.locator(".p-fps,.p-keystrokes").all():
        rect = layer.bounding_box()
        assert (rect["x"] + rect["width"] <= hint["x"]
                or rect["y"] + rect["height"] <= hint["y"]
                or hint["y"] + hint["height"] <= rect["y"]), "Help covers a HUD layer"
    page.mouse.move(1, 1)
    search.fill("missing option")
    expect(main.get_by_text("No matches", exact=False)).to_be_visible()
    expect(volume).to_be_hidden()
    press("Enter")
    focused(search)
    press("Escape")
    reopened()

    # Keyboard navigation must target the setting, not its favorite button.
    search.fill(" mAsTeR  vOl ")
    expect(fov).to_be_hidden()
    press("ArrowDown")
    focused(volume)
    expect(volume).to_have_value("65")
    press("ArrowRight")
    expect(volume).to_have_value("66")
    press("Escape")
    reopened()

    pin.click()
    expect(pin).to_have_attribute("aria-pressed", "true")
    focused(pin)
    favorites.click()
    expect(volume).to_be_visible()
    expect(fov).to_be_hidden()
    search.fill("volume")
    pin.click()
    expect(volume).to_be_hidden()
    focused(search)
    press("Escape")
    expect(favorites).to_have_attribute("aria-pressed", "true")
    all_settings.click()
    expect(pin).to_have_attribute("aria-pressed", "false")
    pin.click()

    search.fill("fov")
    press("Enter")
    focused(fov)
    expect(fov).to_have_value("90")
    press("ArrowLeft")
    expect(fov).to_have_value("89")
    press("Escape")
    reopened()
    recent.click()
    sliders = main.get_by_role("slider")
    expect(sliders).to_have_count(2)
    expect(sliders.first).to_have_accessible_name("Field of view")
    volume.press("ArrowRight")
    focused(volume)
    expect(volume).to_have_value("67")
    expect(sliders.first).to_have_accessible_name("Field of view")

    press("ShiftRight")
    focused(route(page, "world"))
    press("ShiftRight")
    reopened()
    expect(volume).to_have_value("67")
    expect(fov).to_have_value("89")
    favorites.click()
    expect(pin).to_have_attribute("aria-pressed", "true")
    recent.click()
    expect(sliders).to_have_count(2)
    expect(sliders.first).to_have_accessible_name("Master volume")
    expect(sliders.last).to_have_accessible_name("Field of view")

    # The ordinary settings pages should read the same saved preferences.
    for label, destination, control, value in (
        ("Audio", "audio", volume, "67"),
        ("Video", "video", fov, "89"),
    ):
        button(main, label).click()
        route(page, destination)
        expect(control).to_have_value(value)
        press("Escape")
        route(page, "quick")
        focused(button(main, label))
    button(main, "All settings").click()
    route(page, "settings")
    press("Escape")
    route(page, "quick")
    focused(button(main, "All settings"))
    page.reload()
    reopened()
    expect(volume).to_have_value("67")
    expect(fov).to_have_value("89")
    expect(pin).to_have_attribute("aria-pressed", "true")
    recent.click()
    expect(sliders).to_have_count(2)
    expect(sliders.first).to_have_accessible_name("Master volume")
    stable_recent(page, main)
    disabled_fps_editor(page)
    # Coordinates removes the wide gap below the sample keys on short screens.
    expect(main.locator(".p-location")).to_be_visible()
    help_tip.hover()
    expect(tooltip).to_be_visible()
    bounds = tooltip.bounding_box()
    for layer in main.locator(".p-fps,.p-keystrokes,.p-location").all():
        rect = layer.bounding_box()
        assert (rect["x"] + rect["width"] <= bounds["x"]
                or rect["y"] + rect["height"] <= bounds["y"]
                or bounds["y"] + bounds["height"] <= rect["y"]), "Help overlaps a sample"
    page.mouse.move(1, 1)

    # Both origins must reset the query and tab. A chord types a capital
    # letter in the search field, while a lone tap closes Quick.
    press("ShiftRight")
    focused(route(page, "world"))
    for origin in ("world", "pause"):
        if origin == "pause":
            press("Escape")
            route(page, "pause")
        press("ShiftRight")
        reopened()
        press("ShiftRight+KeyV")
        focused(search)
        expect(search).to_have_value("V")
        favorites.click()
        expect(volume).to_be_visible()
        press("ShiftRight")
        previous = route(page, origin)
        if origin == "world":
            focused(previous)
        else:
            focused(previous.get_by_role("button", name=re.compile(r"^Quick settings\b")))
        press("ShiftRight")
        reopened()
        press("Escape")
        route(page, origin)
    press("Escape")
    focused(route(page, "world"))


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    url = path.as_uri()
    errors = []

    def check_request(request):
        if request.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.append("Unexpected network request")
        if path != SOURCE and request.url.startswith("file:") and urldefrag(request.url).url != url:
            errors.append("Standalone preview requested another file")

    page.on("request", check_request)
    page.on("pageerror", lambda error: errors.append(str(error)[:220]))
    page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url + "#quick")
        round_trip(page)
        page.keyboard.press("ShiftRight")
        keep_favorites_end(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed Quick settings, search, favorites, recent, disabled FPS, HUD and reload")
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
