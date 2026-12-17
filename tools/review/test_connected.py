"""Exercise the connected draft using disposable offline Chromium contexts."""
import argparse
from pathlib import Path
import re

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
SIZES = ((1280, 800), (720, 480))


def exercise_profiles(page):
    def button(name, scope=page):
        return scope.get_by_role("button", name=name, exact=True)

    def profile_row(name):
        return page.locator(".kh-entry").filter(
            has=page.get_by_role("heading", name=name, exact=True)
        )

    launcher = page.get_by_role("navigation", name="Launcher")
    dialog = page.get_by_role("dialog")
    home_profile = page.get_by_role("combobox", name="Play profile")
    button("Profiles", launcher).click()
    button("Duplicate Minimal").click()
    dialog.get_by_role("textbox", name="Profile name").fill("Review layout")
    button("Create profile", dialog).click()
    expect(profile_row("Minimal").get_by_text("Active", exact=True)).to_be_visible()
    button("Select", profile_row("Review layout")).click()
    button("Edit Review layout").click()
    expect(button("Delete profile", dialog)).to_be_disabled()
    dialog.get_by_role("textbox", name="Profile name").fill("Revised layout")
    button("Save", dialog).click()

    button("Home", launcher).click()
    expect(home_profile).to_have_value("Revised layout")
    home_profile.select_option("Minimal")
    button("Profiles", launcher).click()
    button("Edit Revised layout").click()
    button("Delete profile", dialog).click()
    button("Cancel", dialog).click()
    expect(profile_row("Revised layout")).to_be_visible()
    button("Edit Revised layout").click()
    button("Delete profile", dialog).click()
    button("Delete", dialog).click()
    expect(profile_row("Revised layout")).to_have_count(0)
    expect(profile_row("Minimal").get_by_text("Active", exact=True)).to_be_visible()
    button("Home", launcher).click()
    expect(home_profile).to_have_value("Minimal")
    expect(home_profile.get_by_role("option", name="Revised layout")).to_have_count(0)


def exercise_recovery(page):
    def button(name, scope=page):
        return scope.get_by_role("button", name=name, exact=True)

    launcher = page.get_by_role("navigation", name="Launcher")
    dialog = page.get_by_role("dialog")
    frame_counter = page.get_by_role("switch", name="Frame counter", exact=True)
    button("Plugins", launcher).click()
    expect(frame_counter).to_be_checked()
    frame_counter.click()
    expect(frame_counter).not_to_be_checked()
    frame_counter.click()
    expect(frame_counter).to_be_checked()

    button("Recovery", launcher).click()
    button("Activate lockdown").click()
    expect(button("End lockdown")).to_be_visible()
    button("Manage").click()
    expect(frame_counter).not_to_be_checked()
    expect(frame_counter).to_be_disabled()
    button("Recovery", launcher).click()
    button("End lockdown").click()
    button("Manage").click()
    expect(frame_counter).to_be_enabled()
    expect(frame_counter).not_to_be_checked()

    button("Details for Frame counter").click()
    button("Remove", dialog).click()
    button("Remove", dialog).click()
    expect(frame_counter).to_have_count(0)
    button("Add plugin").click()
    entry = dialog.locator(".kl-row").filter(has_text="Frame counter")
    button("Review", entry).click()
    button("Install disabled", dialog).click()
    expect(frame_counter).to_be_enabled()
    expect(frame_counter).not_to_be_checked()
    frame_counter.click()
    expect(frame_counter).to_be_checked()


def exercise(browser, stage, width, height):
    page = browser.new_page(
        offline=True,
        reduced_motion="reduce",
        viewport={"width": width, "height": height},
    )
    page.set_default_timeout(3000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))

    def button(name):
        return page.get_by_role("button", name=name, exact=isinstance(name, str))

    def heading(name):
        return page.get_by_role("heading", name=name, exact=True)

    try:
        page.goto(stage.as_uri() + "#welcome")
        expect(heading("Choose your look")).to_be_visible()
        page.locator('[data-action="custom"]').click()
        profile = page.locator('[data-pref="setupProfile"]')
        profile.select_option("Minimal")
        page.locator('[data-pref="setupWallpaper"]').select_option("Dusk")
        button("Continue to Home").click()
        home_profile = page.get_by_role("combobox", name="Play profile")
        expect(home_profile).to_have_value("Minimal")

        button("Play").click()
        expect(button("Minimal")).to_be_visible()
        title = page.locator(".p-title")
        expect(title).to_have_class(re.compile(r"\bp-dusk\b"))
        button("Singleplayer").click()
        expect(heading("Singleplayer")).to_be_visible()
        button("Play Pine Ridge").click()
        expect(page.get_by_text("Pine Ridge", exact=True)).to_be_visible()
        location = page.locator(".p-location")
        expect(location).to_have_count(0)
        button(re.compile(r"^Pause")).click()
        expect(heading("Paused")).to_be_visible()
        button("Settings").click()
        expect(heading("Settings")).to_be_visible()
        coordinates = page.get_by_role("switch", name="Coordinates", exact=True)
        expect(coordinates).not_to_be_checked()
        coordinates.click()
        expect(coordinates).to_be_checked()
        button("Back").click()
        expect(heading("Paused")).to_be_visible()
        button("Resume").click()
        expect(location).to_be_visible()

        button(re.compile(r"^Pause")).click()
        button("Save and quit to title").click()
        expect(button("Minimal")).to_be_visible()
        expect(title).to_have_class(re.compile(r"\bp-dusk\b"))
        button("Back to launcher").click()
        expect(home_profile).to_have_value("Minimal")
        button("Play").click()
        button("Settings").click()
        expect(coordinates).to_be_checked()
        button("Back").click()
        button("Back to launcher").click()
        expect(home_profile).to_have_value("Minimal")
        exercise_profiles(page)
        exercise_recovery(page)
        assert not errors, errors
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path, default=ROOT / "prototypes")
    args = parser.parse_args()
    stage = (args.folder / "stage.html").resolve(strict=True)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
        try:
            for width, height in SIZES:
                exercise(browser, stage, width, height)
                print(f"{width}x{height}: connected walkthrough, profiles and recovery passed")
        finally:
            browser.close()


if __name__ == "__main__":
    main()
