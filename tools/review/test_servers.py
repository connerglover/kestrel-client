"""Exercise sample servers in the offline launcher draft or a single-file export."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def exercise(page):
    home = route(page, "home")
    pin = button(home, "Join Drift in preview")
    summit = button(home, "Join Summit in preview")
    expect(summit).to_be_visible()
    button(home, "All servers").click()
    servers = route(page, "servers")
    search = servers.get_by_role("searchbox", name="Search servers")
    expect(search).to_be_focused()
    favorites = button(servers, "Favorites only")
    clear = button(servers, "Clear filters")
    dialog = page.get_by_role("dialog")
    name = dialog.get_by_label("Server name")
    address = dialog.get_by_label("Server address")
    favorite = dialog.get_by_label("Favorite on launcher")
    alert = dialog.get_by_role("alert")

    # Recover from invalid input without losing the draft or the star.
    search.fill("missing")
    favorites.click()
    button(servers, "Add server").click()
    submit = button(dialog, "Add server")
    name.fill("\u200b")
    address.fill("harbor.example:25566")
    favorite.check()
    submit.click()
    expect(name).to_be_focused()
    expect(name).to_have_attribute("aria-invalid", "true")
    expect(alert).to_contain_text("visible name")
    name.fill("  sUM\u200bMIT ")
    submit.click()
    expect(name).to_be_focused()
    expect(alert).to_contain_text("in use")
    expect(address).to_have_value("harbor.example:25566")
    name.fill("Harbor")
    for invalid in ("https://harbor.example", "har bor.example", "harbor.example:0",
                    "harbor.example:65536", "SUMMIT.example", "summit.example:25565",
                    "bad..host.example", "-bad.example", "bad-.example", "a" * 64 + ".example",
                    "har\\bor.example", "har\u200bbor.example", "\u200b.example"):
        address.fill(invalid)
        submit.click()
        expect(address, f"Rejected address {invalid!r} should retain focus").to_be_focused()
        expect(address).to_have_attribute("aria-invalid", "true")
        expect(alert).to_be_visible()
        expect(alert).not_to_be_empty()
        expect(name).to_have_value("Harbor")
        expect(favorite).to_be_checked()
    address.fill("harbor.example:25566")
    expect(alert).to_be_hidden()
    submit.click()
    expect(button(servers, "Join Harbor")).to_be_focused()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "false")
    expect(button(servers, "Favorite Harbor")).to_have_attribute("aria-pressed", "true")

    # A rename and unpin would hide the edited server under both filters.
    search.fill("HARBOR")
    favorites.click()
    for action in ("Cancel", "Save changes"):
        button(servers, "Edit Harbor").click()
        expect(name).to_have_value("Harbor")
        expect(address).to_have_value("harbor.example:25566")
        expect(favorite).to_be_checked()
        name.fill("Drift")
        address.fill("drift.example:25567")
        favorite.uncheck()
        button(dialog, action).click()
        if action == "Cancel":
            expect(search).to_have_value("HARBOR")
            expect(favorites).to_have_attribute("aria-pressed", "true")
            expect(button(servers, "Edit Harbor")).to_be_focused()
    join = button(servers, "Join Drift")
    star = button(servers, "Favorite Drift")
    expect(join).to_be_focused()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "false")
    expect(star).to_have_attribute("aria-pressed", "false")
    expect(button(servers, "Join Harbor")).to_have_count(0)
    expect(servers.get_by_text("drift.example:25567", exact=True)).to_be_visible()
    search.fill("25567")
    expect(button(servers, "Join Meadow")).to_be_hidden()
    star.click()
    favorites.click()
    star.click()
    expect(join).to_be_hidden()
    expect(servers.get_by_role("status")).to_contain_text("No favorites")
    expect(clear).to_be_focused()
    clear.click()
    expect(search).to_be_focused()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "false")
    star.click()
    button(servers, "Favorite Summit").click()
    button(servers, "Back").click()

    def check_pins():
        route(page, "home")
        expect(pin).to_contain_text("drift.example:25567")
        expect(summit).to_have_count(0)
        expect(button(home, "Join Harbor in preview")).to_have_count(0)
        expect(button(home, "Join Meadow in preview")).to_be_visible()

    check_pins()
    page.reload()
    check_pins()

    # A Home pin must not inherit an unrelated filter and hide the server
    # we just left. Back should go to the launcher that opened the preview.
    button(home, "All servers").click()
    search.fill("meadow")
    favorites.click()
    expect(join).to_be_hidden()
    expect(button(servers, "Join Meadow")).to_be_visible()
    button(servers, "Back").click()
    check_pins()
    pin.click()
    scene = route(page, "world")
    expect(scene.get_by_text("Drift", exact=True)).to_be_in_viewport()
    page.keyboard.press("Escape")
    pause = route(page, "pause")
    expect(pause.locator(".p-caption")).to_contain_text("Drift")
    button(pause, "Disconnect").click()
    route(page, "servers")
    expect(search).to_be_focused()
    expect(search).to_have_value("")
    expect(join).to_be_visible()
    expect(star).to_have_attribute("aria-pressed", "true")
    expect(button(servers, "Favorite Summit")).to_have_attribute("aria-pressed", "false")
    button(servers, "Edit Drift").click()
    expect(address).to_have_value("drift.example:25567")
    expect(favorite).to_be_checked()
    button(dialog, "Cancel").click()
    button(servers, "Back").click()
    check_pins()
    expect(pin).to_be_focused()

    # Remove then recreate before a transient removal notice can time out.
    button(home, "All servers").click()
    button(servers, "Remove Drift").click()
    button(dialog, "Remove server").click()
    expect(servers.get_by_text("Server removed · Offline preview")).to_be_visible()
    button(servers, "Add server").click()
    name.fill("Drift")
    address.fill("drift.example:25567")
    favorite.check()
    submit.click()
    expect(servers.get_by_text("Added · Drift · Offline preview")).to_be_visible()
    expect(page.get_by_text("Server removed", exact=False)).to_be_hidden(timeout=300)

    # A truncated tile still exposes the distinct destination to assistive
    # technology and supplies the full title for a native browser tooltip.
    for suffix, port in (("Alpha", 25566), ("Beta", 25567)):
        label = f"Northwest Championship Invitational Practice {suffix}"
        host = f"northwestchampionshipinvitationalpractice{suffix.lower()}.example:{port}"
        button(servers, "Edit Drift").click()
        name.fill(label)
        address.fill(host)
        button(dialog, "Save changes").click()
        page.keyboard.press("Escape")
        tile = button(home, f"Join {label} in preview")
        expect(tile).to_have_attribute("title", f"{label} · {host}")
        expect(tile).to_have_accessible_description(host)
        button(home, "All servers").click()
        button(servers, f"Edit {label}").click()
        name.fill("Drift")
        button(dialog, "Save changes").click()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, nargs="?", default=SOURCE)
    path = parser.parse_args().path.resolve(strict=True)
    url = path.as_uri()
    digest = sha256(path.read_bytes()).hexdigest() if path != SOURCE else None
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chromium", headless=True)
        try:
            for width, height in ((1280, 800), (720, 480)):
                page = browser.new_page(offline=True, reduced_motion="reduce",
                                        viewport=dict(width=width, height=height))
                page.set_default_timeout(4000)
                errors = []

                def request(req):
                    if req.url.startswith(("http:", "https:", "ws:", "wss:")):
                        errors.append("Unexpected network request")
                    if digest and req.url.startswith("file:") and urldefrag(req.url).url != url:
                        errors.append("Standalone preview requested an external file")

                page.on("request", request)
                page.on("websocket", lambda _: errors.append("Unexpected WebSocket"))
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
                try:
                    page.goto(url)
                    exercise(page)
                    if errors:
                        raise AssertionError(errors)
                    print(f"{width}x{height} passed server validation, edits, filters, pins, reload and disconnect")
                finally:
                    page.close()
        finally:
            browser.close()
    if digest:
        if sha256(path.read_bytes()).hexdigest() != digest:
            raise AssertionError("Export changed during the test.")
        print(f"Standalone SHA-256 {digest}")


if __name__ == "__main__":
    main()
