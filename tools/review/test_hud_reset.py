"""Check that Reset positions restores the connected launcher's original HUD layout."""
import unittest
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


SOURCE = Path(__file__).resolve().parents[2] / "archive" / "prototypes" / "workspace.html"
LAYERS = {"fps": "FPS counter", "keystrokes": "Keystrokes"}


def exercise(page, locked):
    page.goto(SOURCE.as_uri() + "#settings")
    edit = page.get_by_role("button", name="Edit HUD", exact=True)
    edit.click()
    editor = page.frame_locator("#kh-frame")
    widgets = {name: editor.locator("#" + name) for name in LAYERS}

    def click(name):
        editor.get_by_role("button", name=name, exact=True).click()

    def open_layers():
        if not editor.get_by_role("button", name="Reset positions").is_visible():
            click("Layers")

    def check_locks():
        for name, label in LAYERS.items():
            action = "Unlock" if name == locked else "Lock"
            control = editor.get_by_role("button", name=f"{action} {label} position", exact=True)
            expect(control).to_be_visible()

    def positions():
        result = {}
        for name, widget in widgets.items():
            expect(widget).to_be_in_viewport(ratio=1)
            box = widget.bounding_box()
            result[name] = (box["x"], box["y"])
        return result

    def reopen():
        edit.click()
        saved = positions()
        open_layers()
        check_locks()
        click("Done")
        expect(edit).to_be_visible()
        return saved

    # Learn the default from this fresh profile, independently for each viewport.
    start = positions()
    for widget in widgets.values():
        widget.click()
        page.keyboard.press("Shift+ArrowRight")
        page.keyboard.press("ArrowDown")
    moved = positions()
    open_layers()
    if locked:
        click(f"Lock {LAYERS[locked]} position")
    check_locks()
    click("Reset positions")
    reset = positions()
    click("Undo (Ctrl Z)")
    undo = positions()
    click("Redo (Ctrl Y)")
    redo = positions()
    click("Done")
    expect(edit).to_be_visible()
    reopened = reopen()
    # Read back the saved layout from this isolated browser profile.
    page.reload()
    return dict(start=start, moved=moved, reset=reset, undo=undo, redo=redo,
                reopened=reopened, reloaded=reopen())


class HudResetTest(unittest.TestCase):
    def check_size(self, browser, width, height, locked):
        page = browser.new_page(
            offline=True, service_workers="block", reduced_motion="reduce",
            viewport=dict(width=width, height=height),
        )
        page.set_default_timeout(4000)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        try:
            states = exercise(page, locked)
        finally:
            page.close()
        print(f"{width}x{height} locked={locked} {states}", flush=True)
        self.assertEqual(errors, [])
        start = states["start"]
        moved = {name: (x + 10, y + 1) for name, (x, y) in start.items()}
        self.assertEqual(states["moved"], moved)
        self.assertEqual(states["undo"], moved)
        expected = {name: moved[name] if name == locked else start[name] for name in LAYERS}
        for step in ("reset", "redo", "reopened", "reloaded"):
            self.assertEqual(states[step], expected, step)

    def test_reset_unlocked_widgets(self):
        with sync_playwright() as pw:
            browser = pw.chromium.launch(channel="chromium", headless=True)
            try:
                for width, height in ((1280, 800), (720, 480)):
                    for locked in (None, *LAYERS):
                        with self.subTest(width=width, height=height, locked=locked):
                            self.check_size(browser, width, height, locked)
            finally:
                browser.close()


if __name__ == "__main__":
    unittest.main()
