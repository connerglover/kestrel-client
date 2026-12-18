"""Exercise the connected Theme studio in an offline workspace or standalone preview."""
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


PANEL = """.panel {
  fill: #225533;
  gradient: #112244;
  stroke: #77aacc;
  width: 3px;
  radius: 29px;
  opacity: 80%;
  blur: 6px;
}"""


def exercise(page):
    main = route(page, "home")
    launcher = page.get_by_role("navigation", name="Launcher")
    categories = main.get_by_role("toolbar", name="Settings categories")
    visual = button(main, "Visual")
    kss = button(main, "KSS")
    code = main.get_by_role("textbox", name="Panel KSS")
    sample = main.locator("#ks-swatch")
    backdrop = main.locator(".ks-sample")
    message = main.locator("#ks-error")
    corners = main.get_by_role("slider", name="Corners")
    opacity = main.get_by_role("slider", name="Fill opacity")
    wallpaper = main.get_by_role("combobox", name="Background")
    interface = main.get_by_role("combobox", name="Interface")
    accent = main.get_by_role("textbox", name="Accent hex", exact=True)
    reset = button(main, "Reset panel")
    discard = button(main, "Discard draft")

    def open_studio():
        button(launcher, "Settings").click()
        button(categories, "Appearance").click()
        route(page, "themes")
        expect(sample).to_be_visible()

    def reopen():
        button(launcher, "Home").click()
        route(page, "home")
        page.reload()
        route(page, "home")
        open_studio()

    def check_sample(radius, stroke, alpha=0.8):
        expect(sample).to_have_css("border-top-left-radius", f"{radius}px")
        expect(sample).to_have_css("border-top-color", stroke)
        expect(sample).to_have_css("border-top-width", "3px")
        expect(sample).to_have_css("backdrop-filter", "blur(6px)")
        expect(sample).to_have_css(
            "background-image",
            f"linear-gradient(125deg, rgba(34, 85, 51, {alpha}), rgba(17, 34, 68, {alpha}))",
        )

    def check_draft():
        expect(code).to_have_value(invalid)
        expect(code).to_have_attribute("aria-invalid", "true")
        expect(message).to_contain_text("radius")
        check_sample(30, "rgb(51, 102, 153)")

    def check_appearance():
        expect(wallpaper).to_have_value("Dusk")
        expect(interface).to_have_value("Familiar")
        expect(backdrop).to_have_attribute("data-wallpaper", "Dusk")
        expect(accent).to_have_value(re.compile(r"^#89abcd$", re.I))
        expect(page.locator("html")).to_have_css("--accent", "#89abcd")

    open_studio()
    expect(corners).to_have_value("16")
    wallpaper.select_option(label="Valley")
    expect(backdrop).to_have_attribute("data-wallpaper", "Valley")
    valley = backdrop.screenshot(animations="disabled")
    wallpaper.select_option(label="Dusk")
    expect(backdrop).to_have_attribute("data-wallpaper", "Dusk")
    assert backdrop.screenshot(animations="disabled") != valley, "Wallpaper preview did not change"
    interface.select_option(label="Familiar")
    accent.fill("#89abcd")
    accent.press("Tab")
    check_appearance()

    # Search from a different category while the studio is still in Visual.
    button(categories, "Audio").click()
    search = main.get_by_role("searchbox", name="Find a setting")
    search.fill("KSS")
    search.press("Enter")
    route(page, "themes")
    expect(code).to_be_focused()
    expect(code).to_be_in_viewport()
    original = code.input_value()
    code.fill(PANEL)
    expect(code).to_have_attribute("aria-invalid", "false")
    check_sample(29, "rgb(119, 170, 204)")

    visual.click()
    fields = (
        ("Gradient start", "#225533"), ("Gradient end", "#112244"),
        ("Stroke color", "#77aacc"), ("Stroke width", "3"),
        ("Corners", "29"), ("Fill opacity", "80"), ("Glass blur", "6"),
    )
    for name, value in fields:
        expect(main.get_by_label(name, exact=True)).to_have_value(value)
    stroke = main.get_by_label("Stroke color", exact=True)
    hex_field = main.get_by_role("textbox", name="Stroke color hex")
    if page.viewport_size["width"] <= 860:
        stroke.click()
        colors = main.get_by_role("group", name="Quick colors")
        expect(colors).to_be_visible()
        for name in ("Mint", "Sky", "Rose", "Sand", "Snow", "Ink"):
            expect(button(colors, name)).to_be_in_viewport(ratio=1)
        button(colors, "Sky").click()
        expect(hex_field).to_be_focused()
        expect(hex_field).to_have_value(re.compile(r"^#84bedb$", re.I))
        expect(stroke).to_have_value("#84bedb")
        check_sample(29, "rgb(132, 190, 219)")

    stroke.fill("#445566")
    expect(hex_field).to_have_value("#445566")
    hex_field.fill("#12")
    expect(hex_field).to_have_attribute("aria-invalid", "true")
    check_sample(29, "rgb(68, 85, 102)")
    hex_field.press("Control+a")
    page.keyboard.type("#336699")
    expect(hex_field).to_have_attribute("aria-invalid", "false")
    expect(stroke).to_have_value("#336699")
    corners.press("ArrowRight")
    expect(corners).to_have_value("30")
    # Browser undo on a slider used to reach back to the last text field.
    for shortcut in ("Control+z", "Control+y"):
        page.keyboard.press(shortcut)
        expect(corners).to_be_focused()
        expect(hex_field).to_have_value("#336699")
        expect(stroke).to_have_value("#336699")
        expect(sample).to_have_css("border-top-color", "rgb(51, 102, 153)")
    check_sample(30, "rgb(51, 102, 153)")
    kss.click()
    expect(code).to_have_value(re.compile(r"radius:\s*30px;"))
    expect(code).to_have_value(re.compile(r"stroke:\s*#336699;", re.I))
    expect(code).to_have_attribute("aria-invalid", "false")

    # A partially parsed draft must never paint even its valid declarations.
    invalid = PANEL.replace("29px", "55px").replace("#225533", "#eeffaa")
    code.fill(invalid)
    check_draft()
    expect(code).to_have_attribute("aria-describedby", "ks-error")
    expect(message).to_contain_text("before this edit")
    expect(message).to_be_in_viewport(ratio=1)
    expect(sample).to_be_in_viewport(ratio=1)
    reopen()
    check_appearance()
    check_draft()
    visual.click()
    expect(message).to_contain_text("radius")
    expect(message).to_be_in_viewport(ratio=1)
    expect(corners).to_have_value("30")
    for name, _ in fields:
        expect(main.get_by_label(name, exact=True)).to_be_disabled()
    expect(hex_field).to_be_disabled()
    expect(discard).to_be_visible()
    kss.click()
    check_draft()

    repaired = invalid.replace("55px", "21px")
    code.fill(repaired)
    expect(code).to_have_attribute("aria-invalid", "false")
    expect(sample).to_have_css("border-top-left-radius", "21px")
    expect(sample).to_have_css("background-image", re.compile(r"rgba\(238, 255, 170, 0\.8\)"))
    reopen()
    expect(code).to_have_value(repaired)
    expect(code).to_have_attribute("aria-invalid", "false")
    visual.click()
    expect(corners).to_be_enabled()
    expect(corners).to_have_value("21")
    expect(main.get_by_label("Gradient start", exact=True)).to_have_value("#eeffaa")
    reset.click()
    expect(corners).to_have_value("16")
    check_appearance()
    kss.click()
    expect(code).to_have_value(original)
    expect(code).to_have_attribute("aria-invalid", "false")
    expect(sample).to_have_css("border-top-left-radius", "16px")

    # An uninterrupted edit and an edit after Tab have different baselines.
    for commit in (False, True):
        code.fill(PANEL)
        code.press("Control+Home")
        for _ in range(4):
            code.press("ArrowDown")
        code.press("Home")
        for _ in "  width: ":
            code.press("ArrowRight")
        code.press("Shift+ArrowRight")
        page.keyboard.type("6")
        expect(sample).to_have_css("border-top-width", "6px")
        expect(message).to_contain_text("Tab")
        if commit:
            code.press("Tab")
            expect(message).to_contain_text("Valid KSS")
            expect(message).not_to_contain_text("Tab")
            page.keyboard.press("Shift+Tab")
            expect(code).to_be_focused()
        page.keyboard.type("2")
        expect(code).to_have_value(PANEL.replace("3px", "62px"))
        fallback = "6px" if commit else "3px"
        expect(message).to_contain_text("before this edit")
        expect(message).to_contain_text(fallback)
        expect(sample).to_have_css("border-top-width", fallback)

    # Replacing a selection and deleting both digits must keep the same
    # last valid 86%, even as typing passes through 8%, 1% or 10%.
    valid = PANEL.replace("80%", "86%")
    prefix = valid.split("86%", 1)[0]
    code.fill(valid)
    check_sample(29, "rgb(119, 170, 204)", 0.86)
    for edit_keys in (
        ("Shift+ArrowRight", "Shift+ArrowRight"),
        ("ArrowRight", "ArrowRight", "Backspace", "Backspace"),
    ):
        code.press("Control+Home")
        for _ in range(prefix.count("\n")):
            code.press("ArrowDown")
        code.press("Home")
        for _ in prefix.rsplit("\n", 1)[-1]:
            code.press("ArrowRight")
        for key in edit_keys:
            code.press(key)
        page.keyboard.type("101")
        expect(code).to_have_value(valid.replace("86%", "101%"))
        expect(code).to_have_attribute("aria-invalid", "true")
        expect(message).to_contain_text("opacity")
        expect(message).to_contain_text("86%")
        expect(message).to_be_in_viewport(ratio=1)
        expect(sample).to_be_in_viewport(ratio=1)
        check_sample(29, "rgb(119, 170, 204)", 0.86)
        visual.click()
        expect(opacity).to_be_disabled()
        expect(opacity).to_have_value("86")
        expect(message).to_contain_text("86%")
        reset.click()
        expect(opacity).to_be_enabled()
        expect(corners).to_have_value("16")
        button(main, "Undo reset").click()
        expect(opacity).to_be_disabled()
        expect(opacity).to_have_value("86")
        expect(corners).to_have_value("29")
        check_sample(29, "rgb(119, 170, 204)", 0.86)
        kss.click()
        expect(code).to_have_value(valid.replace("86%", "101%"))
        visual.click()
        discard.click()
        expect(opacity).to_be_enabled()
        expect(opacity).to_have_value("86")
        kss.click()
        expect(code).to_have_attribute("aria-invalid", "false")
        expect(code).to_have_value(re.compile(r"opacity:\s*86%;"))
        check_appearance()

    # Start with Visual selected so the command has to open the text editor.
    visual.click()
    button(launcher, "Home").click()
    page.reload()
    route(page, "home")
    page.keyboard.press("Control+k")
    query = page.get_by_role("combobox", name="Search pages and actions")
    expect(query).to_be_focused()
    query.fill("KSS")
    page.keyboard.press("Enter")
    route(page, "themes")
    expect(code).to_be_focused()
    expect(code).to_be_in_viewport()
    expect(code).to_have_value(re.compile(r"opacity:\s*86%;"))

    # Panel edits must leave the saved Home background and menu look intact.
    button(launcher, "Home").click()
    route(page, "home")
    expect(page.locator("html")).to_have_attribute("data-scenery", "dusk")
    expect(button(main, "Play")).to_have_css("background-color", "rgb(137, 171, 205)")
    button(main, "Play").click()
    route(page, "title")
    expect(main.locator(".p-title.p-dusk.p-classic.p-center")).to_be_visible()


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
        print(f"{width}x{height} passed Theme studio search, appearance, KSS recovery, reset and undo")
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
