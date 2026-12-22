"""Offline plugin draft regressions. Use ordinary controls in fresh Chromium contexts."""
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

STAGE = Path(__file__).resolve().parents[2] / "archive" / "prototypes" / "stage.html"


def button(scope, name):
    return scope.get_by_role("button", name=name, exact=True)


def switch(scope, name):
    return scope.get_by_role("switch", name=name, exact=True)


def check_state(control, enabled):
    expect(control).to_be_checked(checked=enabled)
    expect(control).to_have_text("On" if enabled else "Off")


def check_feedback(page, message):
    # A pointer-transparent notice can still hide the label. A successful click
    # alone would miss that regression.
    notice = page.get_by_role("status")
    updates = button(page.get_by_role("main"), "Updates")
    expect(notice).to_contain_text(message)
    expect(notice).to_be_in_viewport(ratio=1)
    expect(updates).to_be_in_viewport(ratio=1)
    a, b = notice.bounding_box(), updates.bounding_box()
    if all(max(a[k], b[k]) < min(a[k] + a[size], b[k] + b[size])
           for k, size in (("x", "width"), ("y", "height"))):
        raise AssertionError(f"{message} notice {a} covers Updates {b}")


def return_to_switch(rail, control):
    before = control.bounding_box()["y"]
    button(rail, "Profiles").click()
    button(rail, "Plugins").click()
    expect(control).to_be_focused()
    expect(control).to_be_in_viewport(ratio=1)
    after = control.bounding_box()["y"]
    if abs(after - before) > 1:
        raise AssertionError(f"{control} moved from y={before} to y={after} on return")


def exercise(page):
    page.goto(STAGE.as_uri() + "#plugins")
    main = page.get_by_role("main")
    rail = page.get_by_role("navigation", name="Launcher")
    dialog = page.get_by_role("dialog")
    details = button(main, "Details for Compass")
    compass = switch(main, "Compass")
    fps = switch(main, "Frame counter")
    keys = switch(main, "Keystrokes")

    # Escape returns to Details and Tab reaches the corresponding switch.
    check_state(compass, True)
    details.click()
    page.keyboard.press("Escape")
    expect(details).to_be_focused()
    page.keyboard.press("Tab")
    expect(compass).to_be_focused()
    page.mouse.wheel(0, 800)
    expect(button(main, "Updates")).to_be_in_viewport(ratio=1)
    page.keyboard.press("Space")
    check_state(compass, False)
    expect(compass).to_be_focused()
    check_feedback(page, "Compass disabled")
    return_to_switch(rail, compass)
    check_state(compass, False)
    check_state(fps, True)
    check_state(keys, True)
    page.keyboard.press("Shift+Tab")
    expect(details).to_be_focused()
    page.keyboard.press("Enter")
    check_state(switch(dialog, "Compass"), False)
    expect(dialog.get_by_text("Off for all profiles")).to_be_in_viewport(ratio=1)
    switch(dialog, "Compass").click()
    check_state(switch(dialog, "Compass"), True)
    page.keyboard.press("Escape")
    expect(details).to_be_focused()
    check_state(compass, True)

    # A shared switch and a profile's HUD layout can give different answers.
    expect(main.get_by_text("Switches apply to all profiles.")).to_be_visible()
    expect(main.get_by_text("Competitive")).to_be_visible()
    expect(keys).to_have_accessible_description("Shown on HUD")
    fps.click()
    check_state(fps, False)
    expect(fps).to_have_accessible_description("Off for all profiles")
    keys.click()
    check_state(keys, False)
    page.keyboard.press("Space")
    check_state(keys, True)
    button(rail, "Home").click()
    main.get_by_role("combobox", name="Play profile").select_option("Minimal")
    button(rail, "Plugins").click()
    expect(keys).to_be_focused()
    check_state(fps, False)
    check_state(keys, True)
    check_state(compass, True)
    expect(main.get_by_text("Minimal")).to_be_visible()
    expect(keys).to_have_accessible_description("Hidden by layout")
    expect(main.get_by_text("Hidden by layout", exact=True)).to_be_visible()
    button(main, "Details for Keystrokes").click()
    check_state(switch(dialog, "Keystrokes"), True)
    expect(dialog.get_by_text("Hidden by layout")).to_be_in_viewport(ratio=1)
    expect(dialog.get_by_text("all profiles")).to_be_visible()
    page.keyboard.press("Escape")
    expect(button(main, "Details for Keystrokes")).to_be_focused()

    # The compact four-row layout can fit without scrolling. Add a fifth
    # sample to exercise a real scroll and check both notices immediately.
    button(main, "Add plugin").click()
    button(dialog, "Choose sample .kplugin").click()
    button(dialog, "Install disabled").click()
    tide = switch(main, "Tide")
    check_state(tide, False)
    tide.hover()
    page.mouse.wheel(0, 800)
    expect(button(main, "Updates")).to_be_in_viewport(ratio=1)
    check_feedback(page, "Installed disabled")
    tide.click()
    check_feedback(page, "Tide enabled")
    return_to_switch(rail, tide)
    check_state(tide, True)
    button(main, "Details for Tide").click()
    button(dialog, "Remove").click()
    button(dialog, "Remove").click()
    expect(tide).to_have_count(0)
    check_feedback(page, "Removed Tide")


def main():
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
        try:
            for width, height in ((1280, 800), (720, 480)):
                context = browser.new_context(offline=True, reduced_motion="reduce",
                                              viewport=dict(width=width, height=height))
                errors = []
                page = context.new_page()
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.set_default_timeout(3000)
                try:
                    exercise(page)
                    if errors:
                        raise AssertionError(errors)
                    print(f"{width}x{height} plugin scope, details, state, focus, scroll and notices passed")
                finally:
                    context.close()
        finally:
            browser.close()


if __name__ == "__main__":
    main()
