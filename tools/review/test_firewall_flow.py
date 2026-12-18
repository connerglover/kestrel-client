"""Exercise simulated permissions and recovery in an isolated offline workspace."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


ONCE = "Allow once"
SESSION = "Allow for session"
SAVED = "Always allow this scope"
NEVER = "Deny without asking again"


def focused(control):
    expect(control).to_be_focused()
    expect(control).to_be_in_viewport(ratio=1)


def install_sample(page):
    main = route(page, "firewall")
    rail = page.get_by_role("navigation", name="Launcher")
    dialog = page.get_by_role("dialog")
    # The practice prompt must not give a subsequently installed package access.
    expect(main.get_by_text("Independent sample · Tide is not installed")).to_be_visible()
    enable_expert(page)
    button(main, "Review request").click()
    expect(dialog.get_by_text("Independent sample · Tide is not installed")).to_be_visible()
    button(dialog, SAVED).click()
    focused(button(main, "Revoke"))
    expect(main.get_by_role("status")).to_contain_text(SAVED)
    expect(page.locator("#status")).to_be_hidden()
    warning = main.locator(".kl-row").filter(has=button(page, "Emergency lockdown"))
    expect(warning).to_be_in_viewport(ratio=1)
    button(rail, "Plugins").click()
    main = route(page, "plugins")
    button(main, "Sources").click()
    button(main, "Add source").click()
    button(dialog, "Add source").click()
    expect(main.get_by_text("Northlight", exact=True)).to_be_visible()
    button(main, "Installed").click()
    button(main, "Add plugin").click()
    expect(dialog.get_by_text("Tide", exact=True)).to_be_visible()
    button(dialog, "Review").click()
    button(dialog, "Install disabled").click()
    tide = main.get_by_role("switch", name="Tide", exact=True)
    expect(tide).not_to_be_checked()
    tide.click()
    expect(tide).to_be_checked()
    button(main, "Details for Tide").click()
    button(dialog, "Permissions").click()
    route(page, "firewall")
    expect(button(main, "Review request")).to_be_enabled()
    expect(button(main, "Revoke all profiles")).to_be_disabled()
    button(main, "Expert Mode").click()
    button(main, "Turn off").click()
    focused(main.get_by_role("heading", name="Before you continue"))
    button(main, "Firewall").click()
    button(main, "Clear log").click()


def enable_expert(page):
    main = route(page, "firewall")
    button(main, "Manage").click()
    route(page, "expert")
    enable = button(main, "Enable Expert Mode")
    expect(enable).to_be_disabled()
    focused(main.get_by_role("heading", name="Before you continue"))
    page.keyboard.press("Tab")
    checks = main.get_by_role("checkbox")
    expect(checks).to_have_count(3)
    focused(checks.first)
    for check in checks.all():
        expect(check).not_to_be_checked()
        check.check()
    phrase = main.get_by_role("textbox", name="Type EXPERT")
    phrase.fill("expert")
    expect(enable).to_be_disabled()
    checks.last.uncheck()
    phrase.fill("EXPERT")
    expect(enable).to_be_disabled()
    checks.last.check()
    enable.click()
    focused(button(main, "Turn off"))
    button(main, "Firewall").click()
    route(page, "firewall")


def exercise_permissions(page):
    main = route(page, "firewall")
    rail = page.get_by_role("navigation", name="Launcher")
    dialog = page.get_by_role("dialog")
    review = button(main, "Review request")
    revoke = button(main, "Revoke")
    forget = button(main, "Forget denial")
    revoke_all = button(main, "Revoke all profiles")

    def profile(name):
        button(rail, "Home").click()
        route(page, "home").get_by_role("combobox", name="Play profile").select_option(name)
        button(rail, "Permissions").click()
        route(page, "firewall")
        expect(main.get_by_text(f"Review plugin access for {name}.")).to_be_visible()

    def request(name):
        review.click()
        expect(dialog.get_by_text("Independent sample")).to_have_count(0)
        for text in (f"Profile · {name}", "Tide 1.0.0 · Northlight", "POST to stats.invalid/frames",
                     "one average FPS value", "No connection or DNS lookup"):
            expect(dialog.get_by_text(text)).to_be_visible()

    def decide(name, decision):
        request(name)
        button(dialog, decision).click()
        expect(dialog).to_be_hidden()
        action = {NEVER: forget, SESSION: revoke, SAVED: revoke}.get(decision, review)
        focused(action)

    def remembered(decision):
        expect(main.get_by_text(f"{decision} · stats.invalid", exact=True)).to_be_visible()
        row = main.locator(".kl-row").filter(has=page.get_by_text("Tide · Send frame averages", exact=True))
        expect(row).to_contain_text("POST to stats.invalid/frames")
        if decision == SAVED:
            expect(row).to_contain_text("without asking")
            expect(main).not_to_contain_text("Each request still needs approval")
        if decision == SESSION:
            expect(row).to_contain_text("until reload")
        expect(review).to_have_count(0)
        expect(forget if decision == NEVER else revoke).to_be_enabled()

    request("Competitive")
    for action in (ONCE, SESSION, SAVED):
        expect(button(dialog, action)).to_be_disabled()
    page.keyboard.press("Escape")
    focused(review)
    expect(button(main, "Clear log")).to_be_disabled()
    decide("Competitive", "Deny")
    denial = main.locator(".kl-row").filter(has=page.get_by_text("Tide · Deny", exact=True))
    expect(denial.get_by_text("Tide · Profile · Competitive", exact=True)).to_be_visible()
    expect(review).to_be_enabled()
    decide("Competitive", NEVER)
    page.reload()
    remembered(NEVER)
    expect(revoke_all).to_be_disabled()
    button(main, "Clear log").click()
    expect(main.get_by_text("No activity", exact=True)).to_be_visible()
    remembered(NEVER)
    profile("Minimal")
    expect(review).to_be_enabled()
    enable_expert(page)
    decide("Minimal", SAVED)
    revoke_all.click()
    focused(review)
    expect(revoke_all).to_be_disabled()
    profile("Competitive")
    remembered(NEVER)
    button(rail, "Recovery").click()
    disable = button(main, "Disable all")
    disable.click()
    focused(disable)
    button(main, "Manage").click()
    tide = main.get_by_role("switch", name="Tide")
    expect(tide).not_to_be_checked()
    tide.click()
    button(rail, "Permissions").click()
    remembered(NEVER)
    button(main, "Expert Mode").click()
    button(main, "Turn off").click()
    button(main, "Firewall").click()
    remembered(NEVER)

    # A refusal is not a grant. Lockdown revokes allows and turns every
    # package off, but the installed package must remember this refusal.
    button(main, "Emergency lockdown").click()
    focused(button(main, "End lockdown"))
    button(main, "End lockdown").click()
    focused(button(main, "Activate lockdown"))
    button(rail, "Permissions").click()
    expect(main.get_by_text("Independent sample · Tide is disabled")).to_be_visible()
    expect(forget).to_have_count(0)
    button(rail, "Plugins").click()
    main.get_by_role("switch", name="Tide").click()
    main.get_by_role("switch", name="Frame counter").click()
    button(rail, "Permissions").click()
    remembered(NEVER)
    forget.click()
    focused(review)
    expect(revoke_all).to_be_disabled()

    enable_expert(page)
    expect(revoke_all).to_be_disabled()
    decide("Competitive", ONCE)
    expect(main.get_by_text("Tide · Allow once", exact=True)).to_be_visible()
    expect(revoke_all).to_be_disabled()
    decide("Competitive", SESSION)
    profile("Minimal")
    decide("Minimal", SAVED)
    profile("Competitive")
    remembered(SESSION)
    page.reload()
    expect(review).to_be_enabled()
    expect(revoke_all).to_be_enabled()
    profile("Minimal")
    remembered(SAVED)
    profile("Competitive")
    decide("Competitive", SESSION)
    revoke.click()
    focused(review)
    profile("Minimal")
    remembered(SAVED)
    profile("Competitive")
    decide("Competitive", SESSION)
    revoke_all.click()
    expect(review).to_be_enabled()
    expect(revoke_all).to_be_disabled()
    profile("Minimal")
    expect(review).to_be_enabled()

    decide("Minimal", SAVED)
    button(main, "Expert Mode").click()
    button(main, "Turn off").click()
    button(main, "Firewall").click()
    expect(revoke_all).to_be_disabled()
    enable_expert(page)
    decide("Minimal", SAVED)
    profile("Competitive")
    decide("Competitive", SESSION)
    button(main, "Emergency lockdown").click()
    focused(button(route(page, "recovery"), "End lockdown"))
    # Check the session grant before a reload can dispose of it independently.
    button(rail, "Permissions").click()
    expect(revoke_all).to_be_disabled()
    expect(revoke).to_have_count(0)
    expect(review).to_be_disabled()


def exercise_recovery(page):
    rail = page.get_by_role("navigation", name="Launcher")
    main = page.get_by_role("main")
    end = button(main, "End lockdown")
    for locked in (True, False):
        # Reload returns to the original #firewall link with saved sample state.
        page.reload()
        route(page, "firewall")
        expect(button(main, "Revoke all profiles")).to_be_disabled()
        expect(main.get_by_text("Off · Plugin network access is blocked.")).to_be_visible()
        expect(button(main, "Review request")).to_be_enabled(enabled=not locked)
        button(rail, "Recovery").click()
        expect(end).to_have_count(int(locked))
        button(main, "Manage").click()
        switches = route(page, "plugins").get_by_role("switch")
        expect(switches).to_have_count(5)
        for control in switches.all():
            expect(control).not_to_be_checked()
            expect(control).to_be_enabled(enabled=not locked)
        button(main, "Sources").click()
        community = main.locator(".kl-row").filter(has_text="Northlight")
        expect(button(community, "Refresh")).to_be_enabled(enabled=not locked)
        if locked:
            button(rail, "Recovery").click()
            end.click()
            focused(button(main, "Activate lockdown"))


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, service_workers="block", reduced_motion="reduce",
                            viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    errors = []
    url = path.as_uri()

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
        page.goto(url + "#firewall")
        route(page, "firewall")
        install_sample(page)
        exercise_permissions(page)
        exercise_recovery(page)
        if errors:
            raise AssertionError(errors)
        print(f"{width}x{height} passed simulated consent, profiles, expiry, revocation, lockdown and recovery")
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
