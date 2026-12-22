"""Exercise the connected draft using disposable offline Chromium contexts."""
import argparse
import json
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


def exercise_plugin_permissions(page):
    launcher = page.get_by_role("navigation", name="Launcher")
    main = page.get_by_role("main")
    dialog = page.get_by_role("dialog")

    def button(name, scope=main):
        return scope.get_by_role("button", name=name, exact=True)

    def row(name, scope=main):
        return scope.locator(".kl-row").filter(has=page.get_by_text(name, exact=True))

    button("Plugins", launcher).click()
    button("Sources").click()
    button("Add source").click()
    button("Cancel", dialog).click()
    expect(row("Northlight")).to_have_count(0)
    button("Add source").click()
    button("Add source", dialog).click()
    expect(row("Northlight")).to_be_visible()
    button("Refresh", row("Northlight")).click()
    expect(page.get_by_text("Offline · Showing cached samples", exact=True)).to_be_visible()

    button("Installed").click()
    button("Add plugin").click()
    button("Review", row("Tide", dialog)).click()
    expect(dialog.get_by_text("Source unknown · Correspondence unverified")).to_be_visible()
    button("Install disabled", dialog).click()
    tide = main.get_by_role("switch", name="Tide", exact=True)
    expect(tide).not_to_be_checked()
    tide.click()
    button("Sources").click()
    button("Remove", row("Northlight")).click()
    expect(row("Northlight")).to_have_count(0)
    button("Installed").click()
    expect(tide).to_be_checked()
    button("Sources").click()
    button("Add source").click()
    button("Add source", dialog).click()
    button("Installed").click()

    button("Details for Tide").click()
    button("Permissions", dialog).click()
    button("Review request").click()
    allow_session = button("Allow for session", dialog)
    expect(allow_session).to_be_disabled()
    button("Deny", dialog).click()
    expect(main.get_by_text("Tide · Deny", exact=True)).to_be_visible()
    button("Expert Mode").click()
    enable = button("Enable Expert Mode")
    expect(enable).to_be_disabled()

    def enable_expert():
        main.get_by_role("checkbox", name="I understand the risks to my device and data.").check()
        main.get_by_role("checkbox", name="I understand the privacy, account and server risks.").check()
        main.get_by_role("checkbox", name="I know how to activate Emergency lockdown.").check()
        phrase = main.get_by_role("textbox", name="Type EXPERT")
        phrase.fill("expert")
        expect(enable).to_be_disabled()
        phrase.fill("EXPERT")
        enable.click()

    enable_expert()
    button("Turn off").click()
    expect(enable).to_be_disabled()
    enable_expert()
    button("Firewall").click()
    button("Review request").click()
    allow_session.click()
    expect(button("Revoke")).to_be_visible()

    button("Home", launcher).click()
    profile = main.get_by_role("combobox", name="Play profile")
    profile.select_option("Competitive")
    button("Firewall", launcher).click()
    expect(button("Review request")).to_be_visible()
    expect(button("Revoke")).to_have_count(0)
    button("Review request").click()
    button("Always allow this scope", dialog).click()
    expect(button("Revoke")).to_be_visible()
    button("Home", launcher).click()
    profile.select_option("Minimal")
    button("Firewall", launcher).click()
    expect(button("Revoke")).to_be_visible()
    button("Revoke").click()
    expect(button("Review request")).to_be_visible()
    expect(button("Revoke all profiles")).to_be_enabled()
    expect(main.get_by_text("Profile decision revoked", exact=True)).to_be_visible()

    # Lockdown must revoke both the current session grant and the saved
    # decision in Competitive, even when initiated from the firewall.
    button("Review request").click()
    allow_session.click()
    expect(button("Revoke")).to_be_visible()
    button("Emergency lockdown").click()
    expect(button("End lockdown")).to_be_visible()
    button("Firewall", launcher).click()
    expect(button("Review request")).to_be_disabled()
    expect(button("Revoke all profiles")).to_be_disabled()
    expect(main.get_by_text("Off · Plugin network access is blocked.")).to_be_visible()
    button("Plugins", launcher).click()
    expect(tide).to_be_disabled()
    expect(tide).not_to_be_checked()
    button("Sources").click()
    expect(button("Refresh", row("Northlight"))).to_be_disabled()
    expect(row("Northlight").get_by_text("Community · Suspended")).to_be_visible()

    # Reopen the saved draft without the initial #welcome shortcut.
    page.goto(page.url.partition("#")[0])
    page.reload()
    expect(button("Refresh", row("Northlight"))).to_be_disabled()
    button("Recovery", launcher).click()
    button("End lockdown").click()
    button("Manage").click()
    expect(tide).to_be_enabled()
    expect(tide).not_to_be_checked()
    button("Sources").click()
    expect(button("Refresh", row("Northlight"))).to_be_enabled()
    button("Home", launcher).click()
    profile.select_option("Competitive")
    button("Firewall", launcher).click()
    expect(button("Review request")).to_be_enabled()
    expect(button("Revoke")).to_have_count(0)
    button("Review request").click()
    expect(allow_session).to_be_disabled()
    button("Deny", dialog).click()


def exercise_settings(page):
    main = page.get_by_role("main")
    search = main.get_by_role("searchbox", name="Find a setting")

    def button(name):
        return main.get_by_role("button", name=name, exact=True)

    def find(query):
        search.fill(query)
        search.press("Enter")

    search.fill("zzzz")
    expect(main.get_by_text("No matching settings.", exact=False)).to_be_visible()
    find("After launch")
    expect(main.get_by_role("combobox", name="After launch")).to_be_focused()
    expect(main.get_by_text("Shared across all profiles in this preview")).to_be_visible()
    find("Jump")
    expect(button("Rebind Jump, Space")).to_be_focused()
    expect(button("Audio")).to_be_in_viewport()
    button("Rebind Jump, Space").click()
    page.keyboard.press("j")
    button("Rebind Forward, W").click()
    page.keyboard.press("k")
    button("Restore Forward to W").click()
    expect(button("Rebind Forward, W")).to_be_focused()
    expect(page.locator("#status")).to_have_text("Forward restored to W")
    expect(button("Rebind Jump, J")).to_be_visible()
    button("Rebind Forward, W").click()
    page.keyboard.press("Space")
    button("Restore Jump to Space").click()
    page.get_by_role("button", name="Swap bindings").click()
    expect(button("Rebind Jump, Space")).to_be_focused()
    expect(button("Rebind Forward, J")).to_be_visible()
    button("Restore defaults").click()
    page.get_by_role("button", name="Restore", exact=True).click()
    expect(page.locator("#status")).to_have_text("All key bindings restored.")
    expect(button("Rebind Forward, W")).to_be_visible()
    find("Master volume")
    master = main.get_by_role("slider", name="Master volume")
    level = main.get_by_role("spinbutton", name="Master volume percent")
    expect(master).to_be_focused()
    level.fill("37")
    level.press("Enter")
    expect(master).to_have_value("37")
    master.press("ArrowLeft")
    expect(level).to_have_value("36")
    button("Resource packs").click()
    button("Move Field notes up").click()
    expect(button("Move Field notes down")).to_be_focused()
    button("Move Field notes down").press("Enter")
    expect(button("Move Field notes up")).to_be_focused()
    button("Audio").click()
    expect(master).to_have_value("36")


def exercise_graphics(page):
    main = page.get_by_role("main")

    def button(name):
        return main.get_by_role("button", name=name, exact=isinstance(name, str))

    def control(role, name):
        return main.get_by_role(role, name=name, exact=True)

    search = control("searchbox", "Find a setting")
    search.fill("frame rate")
    button("Video").click()
    competitive = button(re.compile(r"^Competitive"))
    competitive.click()
    expect(competitive).to_have_attribute("aria-pressed", "true")
    expect(control("slider", "Frame limit")).to_have_value("360")
    expect(control("slider", "Render distance")).to_have_value("12")
    expect(control("switch", "Shadows")).not_to_be_checked()

    adaptive = control("switch", "Adaptive quality")
    target = control("slider", "Target frame rate")
    adaptive.click()
    target.press("ArrowRight")
    expect(target).to_have_value("121")
    button("Open profiler").click()
    expect(main.get_by_text("Sample trace · 32 frames", exact=True)).to_be_visible()
    button("Traversal").click()
    expect(button("Traversal")).to_have_attribute("aria-pressed", "true")
    button("Developer").click()
    expect(main.get_by_text("CPU / GPU", exact=True)).to_be_visible()

    with page.expect_download() as exported:
        button("Export JSON").click()
    download = exported.value
    assert download.suggested_filename == "sample-frames.json"
    sample = json.loads(download.path().read_text(encoding="utf-8"))
    assert sample["simulated"] is True
    frames = sample["frameTimesMs"]
    assert len(frames) == 32 and max(frames) == 14
    expect(main.get_by_text(f"{sum(frames) / len(frames):.2f} ms", exact=True)).to_be_visible()

    button("Video settings").click()
    expect(competitive).to_have_attribute("aria-pressed", "true")
    expect(adaptive).to_be_checked()
    expect(target).to_have_value("121")
    fullscreen = control("switch", "Fullscreen")
    fullscreen.click()
    device = control("combobox", "Graphics device")
    device.select_option("Dedicated GPU")
    shader = control("combobox", "Shader pack")
    shader.select_option("Lightweight")
    expect(control("slider", "Frame limit")).to_have_count(0)
    button("Reset display").click()
    expect(shader).to_have_value("Kestrel")
    expect(fullscreen).not_to_be_checked()
    expect(device).to_have_value("Automatic")
    expect(control("combobox", "Resolution")).to_have_value("1280 × 720")
    expect(target).to_have_value("121")


def exercise_authoring(page):
    main = page.get_by_role("main")

    def button(name, scope=main):
        return scope.get_by_role("button", name=name, exact=True)

    def field(role, name):
        return main.get_by_role(role, name=name, exact=True)

    button("Shader workshop").click()
    frame_limit_row = main.locator(".ks-row").filter(
        has=page.get_by_text("Frame limit", exact=True)
    )
    button("Add", frame_limit_row).click()
    expect(main.get_by_text("4. Frame limit", exact=True)).to_be_visible()
    button("Raise Frame limit").click()
    button("Raise Frame limit").click()
    button("Raise Frame limit").click()
    expect(main.get_by_text("1. Frame limit", exact=True)).to_be_visible()
    expect(button("Raise Frame limit")).to_be_disabled()
    button("Remove Shadows").click()
    button("Use Workshop pack").click()
    expect(field("combobox", "Shader pack")).to_have_value("Workshop")
    settings_order = main.locator(".ks-list input, .ks-list select")
    expect(settings_order.nth(1)).to_have_accessible_name("Frame limit")
    expect(field("switch", "Shadows")).to_have_count(0)
    button("Shader workshop").click()
    expect(main.get_by_text("1. Frame limit", exact=True)).to_be_visible()

    button("Appearance").click()
    corners = field("slider", "Corners")
    expect(corners).to_have_value("16")
    corners.press("ArrowRight")
    button("KSS").click()
    kss = field("textbox", "Panel KSS")
    expect(kss).to_have_value(re.compile(r"radius: 17px;"))
    valid = kss.input_value().replace("radius: 17px;", "radius: 24px;")
    kss.fill(valid)
    swatch = main.locator("#ks-swatch")
    expect(swatch).to_have_css("border-top-left-radius", "24px")
    kss.fill(valid.replace("radius: 24px;", "radius: 99px;"))
    expect(kss).to_have_attribute("aria-invalid", "true")
    expect(swatch).to_have_css("border-top-left-radius", "24px")
    button("Visual").click()
    expect(corners).to_have_value("24")
    button("KSS").click()
    expect(kss).to_have_value(re.compile(r"radius: 99px;"))
    button("Reset panel").click()
    expect(kss).to_have_attribute("aria-invalid", "false")
    expect(swatch).to_have_css("border-top-left-radius", "16px")

    button("Edit HUD").click()
    editor = page.frame_locator('iframe[title="HUD editor"]')
    theme_library = editor.get_by_role("dialog", name="Themes")
    themes = editor.get_by_role("button", name="Themes", exact=True)
    fps = editor.locator("#fps")
    themes.click()
    button("Apply Glacier", theme_library).click()
    expect(fps).to_have_css("color", "rgb(183, 255, 255)")
    themes.click()
    theme_name = theme_library.get_by_role("textbox", name="Theme name")
    theme_name.fill("Ice preview")
    expect(theme_library.get_by_role("combobox", name="Include")).to_have_value("all")
    button("Save theme", theme_library).click()
    with page.expect_download() as exported:
        theme_library.get_by_title("Export Ice preview", exact=True).click()
    download = exported.value
    assert download.suggested_filename == "Ice_preview.hud.json"
    data = json.loads(download.path().read_bytes())
    assert data["name"] == "Ice preview" and data["version"] == 1 and data["scope"] == "all"
    assert set(data["data"]) == {"fps", "keystrokes"}

    def import_theme():
        with page.expect_file_chooser() as chooser:
            button("Import JSON", theme_library).click()
        chooser.value.set_files(download.path())

    save = theme_library.get_by_role("button", name="Apply Ice preview", exact=True)
    import_theme()
    expect(theme_library.get_by_role("status")).to_contain_text("Name already saved")
    expect(save).to_have_count(1)
    theme_library.get_by_title("Remove Ice preview", exact=True).click()
    expect(save).to_have_count(0)
    import_theme()
    expect(save).to_be_visible()
    button("Apply Ember", theme_library).click()
    expect(fps).to_have_css("color", "rgb(255, 206, 148)")
    themes.click()
    save.click()
    expect(fps).to_have_css("color", "rgb(183, 255, 255)")
    button("Done", editor).click()
    expect(main.locator('iframe[title="HUD editor"]')).to_have_count(0)
    expect(page.get_by_text("HUD saved in this preview", exact=True)).to_be_visible()
    expect(button("KSS")).to_have_attribute("aria-pressed", "true")
    expect(swatch).to_have_css("border-top-left-radius", "16px")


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
        exercise_settings(page)
        exercise_graphics(page)
        exercise_authoring(page)
        button("Back").click()
        button("Singleplayer").click()
        button("Play Pine Ridge").click()
        expect(page.locator(".p-fps")).to_have_css("color", "rgb(183, 255, 255)")
        expect(location).to_be_visible()
        button(re.compile(r"^Pause")).click()
        button("Save and quit to title").click()
        button("Back to launcher").click()
        expect(home_profile).to_have_value("Minimal")
        exercise_profiles(page)
        exercise_recovery(page)
        exercise_plugin_permissions(page)
        assert not errors, errors
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path, default=ROOT / "archive" / "prototypes")
    args = parser.parse_args()
    stage = (args.folder / "stage.html").resolve(strict=True)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
        try:
            for width, height in SIZES:
                exercise(browser, stage, width, height)
                print(f"{width}x{height}: connected walkthrough, profiles, recovery, graphics, authoring and plugin permissions passed")
        finally:
            browser.close()


if __name__ == "__main__":
    main()
