"""Check sample migration, backups and updates in the offline launcher draft or standalone export."""
import argparse
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_workspace import SOURCE, button, route
else:
    from test_workspace import SOURCE, button, route


def open_page(page, title):
    button(page.get_by_role("navigation", name="Launcher"), title).click()
    return route(page, title.lower())


def feedback(main, text, target):
    # Compact confirmations must not obscure the affected row or action.
    notice = main.get_by_role("status").filter(has_text=text)
    expect(notice).to_be_in_viewport(ratio=1)
    expect(main.page.locator("#status")).to_be_hidden()
    expect(target).to_be_focused()
    expect(target).to_be_in_viewport(ratio=1)


def migration(page):
    main = open_page(page, "Files")
    dialog = page.get_by_role("dialog")
    button(main, "Import").click()
    route(page, "migration")
    source = main.get_by_role("combobox", name="Source", exact=True)
    folder = button(main, "Select folder")
    copy = button(main, "Copy selected")
    expect(folder).to_be_disabled()
    source.select_option("Vanilla")
    expect(source).to_be_focused()
    folder.click()
    expect(dialog).to_contain_text("Vanilla / Personal")
    button(dialog, "Cancel").click()
    expect(copy).to_be_hidden()
    folder.click()
    button(dialog, "Use folder").click()
    main.get_by_role("checkbox", name="Screenshots").check()
    expect(copy).to_be_enabled()

    # A different source needs a new choice of both folder and categories.
    source.select_option("Prism")
    expect(source).to_be_focused()
    expect(copy).to_be_hidden()
    folder.click()
    expect(dialog).to_contain_text("Prism / Personal")
    button(dialog, "Use folder").click()
    expect(main.get_by_role("checkbox")).to_have_count(5)
    expect(main.get_by_role("checkbox").first).to_be_focused()
    expect(main.get_by_role("checkbox", name="Screenshots")).not_to_be_checked()
    expect(copy).to_be_disabled()
    expect(main).to_contain_text("Accounts, tokens, plugins and unrelated files are excluded.")
    keys = main.get_by_role("checkbox", name="Keybindings")
    worlds = main.get_by_role("checkbox", name="Worlds")
    keys.check()
    worlds.check()
    button(main, "Backups").click()
    button(main, "Import").click()
    expect(keys).to_be_checked()
    expect(worlds).to_be_checked()
    copy.click()
    edit = button(main, "Edit selection")
    feedback(main, "Originals preserved", edit)
    summary = main.get_by_text("Last preview · Prism · Keybindings, Worlds", exact=True)
    expect(summary).to_be_visible()
    expect(copy).to_be_hidden()
    page.reload()
    open_page(page, "Files")
    button(main, "Import").click()
    expect(source).to_have_value("Prism")
    expect(summary).to_be_visible()
    expect(copy).to_be_hidden()
    expect(source).to_be_focused()
    source.select_option("Vanilla")
    expect(edit).to_be_hidden()
    source.select_option("Prism")
    expect(edit).to_be_visible()
    edit.click()
    expect(keys).to_be_checked()
    expect(worlds).to_be_checked()
    keys.uncheck()
    copy.click()
    expect(main.get_by_text("Last preview · Prism · Worlds", exact=True)).to_be_visible()
    expect(summary).to_be_hidden()


def backups(page):
    main = route(page, "migration")
    dialog = page.get_by_role("dialog")
    button(main, "Backups").click()
    route(page, "backups")
    schedule = main.get_by_role("combobox", name="When")
    retention = main.get_by_role("combobox", name="Keep")
    expect(main).to_contain_text("No backups yet")
    schedule.select_option("Before updates")
    retention.select_option("30 days")
    # Force both clicks into one second, regardless of machine speed.
    page.clock.set_fixed_time("2026-12-17T13:00:00Z")
    create = button(main, "Back up now")
    rows = main.locator(".kl-row").filter(has=button(page, "Restore"))
    titles = rows.locator("strong")
    create.click()
    feedback(main, "Sample backup created", create)
    expect(titles).to_be_in_viewport(ratio=1)
    first = titles.inner_text()
    create.click()
    expect(titles).to_have_count(2)
    second = titles.first.inner_text()
    if first == second:
        raise AssertionError(f"Indistinguishable restore points: {first}")
    expect(titles).to_have_text([second, first])
    for action in ("Restore", "Delete"):
        button(rows.last, action).click()
        expect(dialog).to_contain_text(first)
        button(dialog, "Cancel").click()
        expect(titles).to_have_text([second, first])

    page.reload()
    open_page(page, "Files")
    button(main, "Open Backups").click()
    button(dialog, "Manage Backups").click()
    route(page, "backups")
    expect(schedule).to_have_value("Before updates")
    expect(retention).to_have_value("30 days")
    expect(titles).to_have_text([second, first])
    button(rows.first, "Restore").click()
    expect(dialog).to_contain_text(second)
    button(dialog, "Restore").click()
    feedback(main, "Restore preview complete", button(rows.first, "Restore"))
    expect(titles).to_have_text([second, first])
    button(rows.last, "Delete").click()
    expect(dialog).to_contain_text(first)
    button(dialog, "Delete").click()
    expect(titles).to_have_text([second])
    feedback(main, "Restore point removed", button(rows, "Restore"))
    page.reload()
    open_page(page, "Files")
    button(main, "Backups").click()
    expect(titles).to_have_text([second])


def updates(page):
    main = open_page(page, "Updates")
    dialog = page.get_by_role("dialog")
    channel = main.get_by_role("combobox", name="Channel", exact=True)
    checks = main.get_by_role("combobox", name="Check", exact=True)
    client = main.locator(".kl-row").filter(has_text="Kestrel ·")
    frames = main.locator(".kl-row").filter(has_text="Frame counter ·")
    empty = button(main, "Install selected (0)")
    install = button(main, "Install selected (1)")
    client.get_by_role("checkbox").check()
    channel.select_option("Beta")
    expect(client.get_by_role("checkbox")).not_to_be_checked()
    expect(empty).to_be_disabled()
    checks.select_option("Weekly")
    button(main, "Check now").click()
    feedback(main, "Showing cached samples", button(main, "Check now"))
    expect(empty).to_be_disabled()
    client.get_by_role("checkbox").check()
    frames.get_by_role("checkbox").check()
    expect(button(main, "Install selected (2)")).to_be_enabled()
    button(frames, "Pin").click()
    expect(button(frames, "Resume")).to_be_focused()
    expect(install).to_be_enabled()
    button(client, "Skip").click()
    expect(button(client, "Resume")).to_be_focused()
    expect(empty).to_be_disabled()
    page.reload()
    open_page(page, "Updates")
    expect(channel).to_have_value("Beta")
    expect(checks).to_have_value("Weekly")
    expect(frames).to_contain_text("Pinned to 1.0.0")
    expect(client).to_contain_text("Skipped 1.1.0")
    button(client, "Resume").click()
    expect(button(client, "Pin")).to_be_focused()
    expect(client.get_by_role("checkbox")).not_to_be_checked()
    client.get_by_role("checkbox").check()
    install.click()
    feedback(main, "Sample updates installed", button(client, "Roll back"))
    expect(empty).to_be_disabled()
    page.reload()
    open_page(page, "Updates")
    expect(client).to_contain_text("Kestrel · 1.1.0")
    expect(frames).to_contain_text("Pinned to 1.0.0")
    button(client, "Roll back").click()
    expect(dialog).to_contain_text("Roll back Kestrel?")
    button(dialog, "Cancel").click()
    expect(client).to_contain_text("Kestrel · 1.1.0")
    button(client, "Roll back").click()
    button(dialog, "Roll back").click()
    button(frames, "Resume").click()
    page.reload()
    open_page(page, "Updates")
    for row in (client, frames):
        expect(row).to_contain_text("1.0.0")
        expect(row).to_contain_text("1.1.0 available")
        expect(row.get_by_role("checkbox")).not_to_be_checked()
    expect(empty).to_be_disabled()

    # Removing and restoring a source must not revive a previous install choice.
    frames.get_by_role("checkbox").check()
    button(main, "Manage sources").click()
    button(main, "Remove").click()
    open_page(page, "Updates")
    expect(frames).to_be_hidden()
    expect(empty).to_be_disabled()
    button(main, "Manage sources").click()
    button(main, "Restore offline").click()
    open_page(page, "Updates")
    expect(frames.get_by_role("checkbox")).not_to_be_checked()
    expect(empty).to_be_disabled()


def changed_permissions(page):
    # Tide's sample release requests additional access. Bulk updates must
    # leave it untouched until the user reviews that release separately.
    main = route(page, "updates")
    dialog = page.get_by_role("dialog")
    button(main, "Manage sources").click()
    button(main, "Add source").click()
    button(dialog, "Add source").click()
    button(main, "Installed").click()
    button(main, "Add plugin").click()
    button(dialog, "Review").click()
    expect(dialog).to_contain_text("Tide")
    button(dialog, "Install disabled").click()
    open_page(page, "Updates")
    tide = main.locator(".kl-row").filter(has_text="Tide ·")
    expect(tide.get_by_role("checkbox")).to_have_count(0)
    for name in ("Update Kestrel", "Update Frame counter"):
        main.get_by_role("checkbox", name=name).check()
    button(main, "Install selected (2)").click()
    expect(button(main, "Roll back")).to_have_count(2)
    expect(main.get_by_text("Frame counter · 1.1.0", exact=True)).to_be_in_viewport(ratio=1)
    expect(tide).to_contain_text("Tide · 1.0.0")
    button(tide, "Review").click()
    expect(dialog).to_contain_text("stats.invalid")
    button(dialog, "Cancel").click()
    expect(tide).to_contain_text("Tide · 1.0.0")
    button(tide, "Review").click()
    button(dialog, "Install without grants").click()
    page.reload()
    open_page(page, "Updates")
    expect(tide).to_contain_text("Tide · 1.1.0")
    expect(button(main, "Roll back")).to_have_count(3)
    open_page(page, "Plugins")
    button(main, "Details for Tide").click()
    expect(dialog).to_contain_text("Tide · 1.1.0")
    expect(dialog.get_by_role("switch", name="Tide")).not_to_be_checked()


def exercise(page):
    route(page, "home")
    migration(page)
    backups(page)
    updates(page)
    changed_permissions(page)


def run(browser, path, width, height):
    page = browser.new_page(offline=True, service_workers="block", reduced_motion="reduce",
                            viewport=dict(width=width, height=height))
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
        print(f"{width}x{height} passed sample migration, restore points, update selection and rollback")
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
