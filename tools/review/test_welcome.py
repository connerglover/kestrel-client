"""Fixed first-launch probe. Compare interaction outcomes separately from reviewer opinions."""
import argparse
import hashlib
import json
from pathlib import Path

from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[2]
SIZES = [(1280, 800), (720, 480)]


def exercise(browser, folder, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.set_default_timeout(3000)
    try:
        page.goto((folder / "stage.html").as_uri() + "#welcome")

        def button(action):
            return page.locator(f'[data-action="{action}"]')

        def field(name):
            return page.locator(f'[data-pref="setup{name}"]')

        def values():
            return {name: field(name).input_value() for name in ("Profile", "Wallpaper", "Mouse", "Menu")}

        expect(button("exp:1")).to_be_checked()
        initial_focus = button("exp:1").evaluate("b=>b===document.activeElement")
        button("exp:1").click()
        page.keyboard.press("Tab")
        tab_to_edit = button("custom").count() == 1 and button("custom").evaluate("b=>b===document.activeElement")
        button("custom").click()
        field("Wallpaper").select_option("Dusk")
        field("Profile").select_option("Minimal")
        field("Mouse").select_option("Buttons only")
        intended = values()
        field("Mouse").select_option("Hidden")
        expect(field("Mouse")).to_have_value("Hidden")
        field("Mouse").select_option("Buttons only")
        recovered = values() == intended
        button("finish").click()
        expect(page.locator("#pickProfile")).to_have_value("Minimal")
        page.get_by_role("button", name="Edit look", exact=True).click()
        clicks = 1
        if not field("Mouse").is_visible():
            button("custom").click()
            clicks += 1
        restored = values() == intended
        first_focused = page.locator("select:visible").first.evaluate("b=>b===document.activeElement")
        page.keyboard.press("Tab")
        tab_to_menu = field("Menu").evaluate("b=>b===document.activeElement")
        if errors:
            raise AssertionError(errors)
        return dict(size=[width, height], initial_focus=initial_focus, tab_to_customize=tab_to_edit, corrected_mouse=recovered,
                    edit_clicks=clicks, restored=restored, first_field_focused=first_focused,
                    tab_to_menu=tab_to_menu)
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path, default=ROOT / "prototypes")
    parser.add_argument("--measure", action="store_true", help="Record a historical baseline without enforcing today's targets.")
    args = parser.parse_args()
    folder = args.folder.resolve(strict=True)
    fingerprint = hashlib.sha256()
    for path in sorted(folder.iterdir()):
        if path.is_file():
            fingerprint.update(path.name.encode() + b"\0" + hashlib.sha256(path.read_bytes()).digest())
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chromium", headless=True)
        runs = [[exercise(browser, folder, *size) for size in SIZES] for _ in range(2)]
        print(json.dumps(dict(browser=browser.version, prototype=fingerprint.hexdigest(), runs=runs)))
        browser.close()
    if runs[0] != runs[1]:
        raise SystemExit("Same-build results differed. Do not compare drafts.")
    if not args.measure:
        for result in runs[0]:
            if result["edit_clicks"] != 1 or not all(value for value in result.values() if type(value) is bool):
                raise SystemExit("First-launch regression. Inspect recorded outcomes.")


if __name__ == "__main__":
    main()
