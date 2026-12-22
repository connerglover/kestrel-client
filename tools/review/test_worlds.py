"""Exercise the offline sample world list in the launcher or its single-file export."""
import argparse
import re
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

SOURCE = Path(__file__).resolve().parents[2] / "archive" / "prototypes" / "workspace.html"


def button(scope, name):
    return scope.get_by_role("button", name=name, exact=True)


def exercise(page):
    dialog = page.get_by_role("dialog")
    title = dialog.get_by_label("World name")
    search = page.get_by_role("searchbox", name="Search worlds")
    favorites = button(page, "Favorites only")
    clear = button(page, "Clear filters")
    original = button(page, "Play Pine Ridge")
    created = "Cédar & Snow"
    renamed = "Boulder Pass"

    def open_worlds():
        button(page, "Worlds").click()
        expect(original).to_be_visible()
        expect(search).to_have_value("")
        expect(favorites).to_have_attribute("aria-pressed", "false")

    def check_options(difficulty, commands):
        expect(dialog.get_by_label("Game mode")).to_have_value("Creative")
        expect(dialog.get_by_label("Difficulty")).to_have_value(difficulty)
        expect(dialog.get_by_label("World type")).to_have_value("Flat")
        expect(dialog.get_by_label("Seed")).to_have_value("1894701")
        expect(dialog.get_by_label("Allow commands")).to_be_checked(checked=commands)

    open_worlds()
    favorites.click()
    expect(original).to_be_hidden()
    empty = page.get_by_role("status").filter(has_text=re.compile("favorite", re.I))
    expect(empty).to_be_visible()
    clear.click()
    expect(original).to_be_visible()
    expect(search).to_be_focused()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "false")

    # A new, unstarred world would be hidden by both of these filters.
    favorites.click()
    search.fill("missing")
    expect(original).to_be_hidden()
    button(page, "Create world").click()
    submit = button(dialog, "Create world")
    expect(submit).to_be_in_viewport(ratio=1)
    title.fill("\u200b")
    submit.click()
    expect(dialog.get_by_role("alert")).to_contain_text("Enter a visible name")
    # HTML collapses repeated spaces, so the visible name is a duplicate.
    title.fill("  pine  RIDGE  ")
    dialog.get_by_label("Game mode").select_option("Creative")
    dialog.get_by_label("Difficulty").select_option("Hard")
    dialog.get_by_label("World type").select_option("Flat")
    dialog.get_by_label("Seed").fill("1894701")
    dialog.get_by_label("Allow commands").check()
    submit.click()
    expect(dialog.get_by_role("alert")).to_contain_text("name is in use")
    expect(title).to_be_focused()
    expect(submit).to_be_in_viewport(ratio=1)
    title.fill(created)
    submit.click()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "false")
    expect(button(page, f"Play {created}")).to_be_in_viewport()
    expect(original).to_be_visible()

    # A decomposed accent must not create two visually identical labels.
    button(page, "Edit Pine Ridge").click()
    title.fill("Ce\u0301dar & Snow")
    button(dialog, "Save changes").click()
    expect(dialog.get_by_role("alert")).to_contain_text("name is in use")
    button(dialog, "Cancel").click()
    expect(original).to_be_visible()

    sort = button(page, "Sort")
    sort.click()
    button(dialog, "Reverse order").click()
    expect(sort).to_be_focused()

    # After a reorder the remaining favorite must retain the correct action target.
    button(page, "Favorite Pine Ridge").click()
    button(page, f"Favorite {created}").click()
    favorites.click()
    button(page, "Favorite Pine Ridge").click()
    expect(original).to_be_hidden()
    expect(button(page, f"Favorite {created}")).to_be_focused()
    button(page, f"Favorite {created}").click()
    expect(clear).to_be_focused()
    clear.click()
    button(page, f"Favorite {created}").click()
    favorites.click()

    # Escape clears just the query. Rename reveals the changed result.
    search.fill("missing")
    expect(button(page, f"Play {created}")).to_be_hidden()
    search.press("Escape")
    expect(search).to_have_value("")
    expect(original).to_be_hidden()
    search.fill("Snow")
    expect(clear).to_be_visible()
    button(page, f"Edit {created}").click()
    expect(title).to_have_value(created)
    check_options("Hard", True)
    title.fill(renamed)
    dialog.get_by_label("Difficulty").select_option("Peaceful")
    dialog.get_by_label("Allow commands").uncheck()
    expect(button(dialog, "Save changes")).to_be_in_viewport(ratio=1)
    button(dialog, "Save changes").click()
    expect(search).to_have_value("")
    expect(favorites).to_have_attribute("aria-pressed", "true")
    expect(button(page, f"Play {renamed}")).to_be_focused()
    expect(button(page, f"Play {renamed}")).to_be_in_viewport()
    button(page, f"Delete {renamed}").click()
    expect(dialog).to_contain_text(renamed)
    expect(button(dialog, "Cancel")).to_be_focused()
    page.keyboard.press("Enter")
    expect(dialog).to_have_count(0)
    expect(button(page, f"Play {renamed}")).to_be_visible()

    # Reload the same context to check persistence without reading application state.
    page.reload()
    open_worlds()
    expect(button(page, f"Play {created}")).to_have_count(0)
    expect(button(page, f"Favorite {renamed}")).to_have_attribute("aria-pressed", "true")
    search.fill("bOuLdEr")
    expect(original).to_be_hidden()
    button(page, f"Edit {renamed}").click()
    check_options("Peaceful", False)
    button(dialog, "Cancel").click()
    clear.click()
    expect(original).to_be_visible()
    expect(search).to_be_focused()
    search.fill("Pass")
    button(page, f"Delete {renamed}").click()
    button(dialog, "Delete world").click()
    expect(clear).to_be_focused()
    clear.click()
    expect(original).to_be_visible()
    page.reload()
    open_worlds()
    expect(button(page, f"Play {renamed}")).to_have_count(0)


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
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.on("console", lambda msg: errors.append(msg.text[:220]) if msg.type == "error" else None)
                try:
                    page.goto(url)
                    exercise(page)
                    if errors:
                        raise AssertionError(errors)
                    print(f"{width}x{height} passed creation, filters, favorites, edit, cancel and reload")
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
