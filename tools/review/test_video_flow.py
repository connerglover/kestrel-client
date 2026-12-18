"""Check saved video preferences in the offline launcher draft or standalone export."""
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


def adjust(slider, start, target, page_steps=0):
    """Exercise continuous keyboard adjustment across rerenders without refocusing."""
    expect(slider).to_have_value(str(start))
    slider.focus()
    keyboard = slider.page.keyboard
    for _ in range(page_steps):
        keyboard.press("PageDown")
    remaining = target - int(slider.input_value())
    for _ in range(abs(remaining)):
        keyboard.press("ArrowRight" if remaining > 0 else "ArrowLeft")
    expect(slider).to_be_focused()
    expect(slider).to_have_value(str(target))


def exercise(page):
    main = route(page, "video")
    competitive = main.get_by_role("button", name=re.compile(r"^Competitive\b"))
    summary = main.locator("#ks-preset-summary")
    saved = main.locator("#ks-saved-summary")
    shader = main.get_by_role("combobox", name="Shader pack", exact=True)
    resolution = main.get_by_role("combobox", name="Resolution", exact=True)
    gpu = main.get_by_role("combobox", name="Graphics device", exact=True)
    fullscreen = main.get_by_role("switch", name="Fullscreen", exact=True)
    cap = main.get_by_role("slider", name="Frame limit", exact=True)
    fov = main.get_by_role("slider", name="Field of view", exact=True)
    adaptive = main.get_by_role("switch", name="Adaptive quality", exact=True)
    target = main.get_by_role("slider", name="Target frame rate", exact=True)
    guidance = main.locator("#ks-target-hint")

    def check_summary(label, name, limit):
        expect(label).to_be_visible()
        expect(label).to_contain_text(name)
        expect(label).to_contain_text(f"{limit} fps")
        expect(label).to_contain_text("12 chunks")

    def check_recovery(custom):
        expect(shader).to_have_value("Kestrel")
        expect(saved).to_be_hidden()
        expect(fullscreen).not_to_be_checked()
        expect(gpu).to_have_value("Automatic")
        expect(resolution).to_have_value("1280 × 720")
        expect(adaptive).to_be_checked()
        expect(target).to_have_value("121")
        expect(fov).to_have_value("83")
        expect(cap).to_have_value("240" if custom else "360")
        expect(guidance).to_contain_text("Target 121 fps")
        expect(guidance).to_contain_text("Limit 240 fps" if custom else "Limit 360 fps")
        expect(competitive).to_have_attribute("aria-pressed", "false" if custom else "true")
        check_summary(summary, "Custom" if custom else "Competitive", 240 if custom else 360)

    competitive.click()
    expect(competitive).to_have_attribute("aria-pressed", "true")
    expect(main.get_by_role("slider", name="Render distance")).to_have_value("12")
    expect(main.get_by_role("switch", name="Shadows", exact=True)).not_to_be_checked()
    check_summary(summary, "Competitive", 360)
    adjust(cap, 360, 359)
    expect(competitive).to_have_attribute("aria-pressed", "false")
    check_summary(summary, "Custom", 359)
    page.keyboard.press("ArrowRight")
    expect(cap).to_have_value("360")
    expect(competitive).to_have_attribute("aria-pressed", "true")
    check_summary(summary, "Competitive", 360)
    adjust(cap, 360, 240, page_steps=2)
    expect(competitive).to_have_attribute("aria-pressed", "false")
    check_summary(summary, "Custom", 240)
    adjust(fov, 90, 83)
    adaptive.click()
    adjust(target, 120, 121)
    # A target higher than the cap needs an explanation, not a silent clamp.
    target.press("End")
    expect(target).to_have_value("360")
    expect(cap).to_have_value("240")
    expect(guidance).to_contain_text("240 fps limit takes priority")
    adjust(target, 360, 121, page_steps=7)
    expect(guidance).to_contain_text("Target 121 fps")
    gpu.select_option(label="Dedicated GPU")
    resolution.select_option(label="1920 × 1080")
    fullscreen.click()
    expect(gpu).to_have_value("Dedicated GPU")
    expect(fullscreen).to_be_checked()

    shader.select_option(label="Lightweight")
    expect(shader).to_have_value("Lightweight")
    expect(resolution).to_have_value("1920 × 1080")
    for hidden in (cap, fov, adaptive, target, competitive, gpu, fullscreen):
        expect(hidden).to_be_hidden()
    check_summary(saved, "Custom", 240)
    button(main, "Reset display").click()
    expect(resolution).to_be_focused()
    expect(resolution).to_be_in_viewport(ratio=1)
    check_recovery(custom=True)

    # Reload from browser storage, then reapply the preset. The cap belongs
    # to the preset while the field of view and adaptive target stay personal.
    page.reload()
    check_recovery(custom=True)
    competitive.click()
    check_recovery(custom=False)
    page.reload()
    check_recovery(custom=False)

    # The remaining search at the bottom of Performance must reach the same
    # control as Find a setting, even from non-text inputs.
    search = page.get_by_role("combobox", name="Search pages and actions")
    for start, label, destination in [(adaptive, "Target frame rate", target),
                                      (target, "Adaptive quality", adaptive)]:
        start.focus()
        page.keyboard.press("Control+k")
        expect(search).to_be_focused()
        search.fill(label)
        search.press("Enter")
        expect(destination).to_be_focused()
        expect(destination).to_be_in_viewport(ratio=1)

    main.get_by_role("button", name=re.compile(r"^Potato\b")).click()
    shader.select_option(label="Lightweight")
    page.locator("#ws-search").click()
    search.fill("Frame limit")
    expect(page.locator(".cmd-none")).to_contain_text("shader pack")
    search.fill("shader pack")
    search.press("Enter")
    expect(shader).to_be_focused()
    expect(shader).to_have_value("Lightweight")
    button(main, "Reset display").click()
    expect(resolution).to_be_focused()
    expect(cap).to_have_value("60")
    notice = main.get_by_role("status").filter(has_text="Windowed")
    expect(notice).to_be_in_viewport(ratio=1)
    assert notice.bounding_box()["y"] + notice.bounding_box()["height"] < resolution.bounding_box()["y"]
    expect(page.locator("#status")).to_be_hidden()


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
        page.goto(url + "#video")
        exercise(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed presets, custom values, Lightweight, display recovery and reload")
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
