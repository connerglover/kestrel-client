"""Offline Chromium checks for plugin icons, motion preferences and keyboard switches."""
from playwright.sync_api import expect, sync_playwright

if __package__:
    from .test_plugins import check_state, switch
    from .test_workspace import SOURCE, button, route
else:
    from test_plugins import check_state, switch
    from test_workspace import SOURCE, button, route


def check_still(main):
    # Inspect computed styles even after short transitions would have finished.
    moving = main.evaluate("""root => [root, ...root.querySelectorAll('*')].flatMap(el =>
        [null, '::before', '::after'].flatMap(pseudo => {
            const style = getComputedStyle(el, pseudo)
            if (style.animationName === 'none' &&
                style.transitionDuration.split(',').every(t => parseFloat(t) === 0)) return []
            return [[el.localName, el.getAttribute('class'), pseudo,
                     style.animationName, style.transitionDuration]]
        }))""")
    if moving:
        raise AssertionError(f"Motion still enabled on Plugins: {moving}")


def exercise(page, mode):
    page.emulate_media(reduced_motion="reduce" if mode == "system" else "no-preference")
    page.goto(SOURCE.as_uri() + "#plugins")
    if mode == "launcher":
        nav = page.get_by_role("navigation", name="Launcher")
        button(nav, "Settings").click()
        switch(route(page, "settings"), "Interface motion").uncheck()
        button(nav, "Plugins").click()

    main = route(page, "plugins")
    icons = main.locator(".kl-row .kl-icon")
    expect(icons).to_have_count(4)
    switches = main.locator(".kl-row .kl-switch")
    expect(switches).to_have_count(4)
    if mode == "default":
        # The two opt-outs should be compared with a switch that normally moves.
        if not switches.first.evaluate("""el => getComputedStyle(el, '::after')
                .transitionDuration.split(',').some(t => parseFloat(t) > 0)"""):
            raise AssertionError("Missing plugin switch transition with motion enabled")
    else:
        check_still(main)

    button(main, "Details for Frame counter").click()
    page.keyboard.press("Escape")
    for index, name in enumerate(("Frame counter", "Keystrokes", "Account switcher", "Compass")):
        if index:
            page.keyboard.press("Tab")
        expect(button(main, f"Details for {name}")).to_be_focused()
        control = switch(main, name)
        for key, enabled in (("Tab", True), ("Space", False), ("Enter", True)):
            page.keyboard.press(key)
            expect(control).to_be_focused()
            check_state(control, enabled)
            icon = icons.nth(index)
            expect(icon.locator("svg")).to_be_visible()
            expect(icon).to_have_css("background-image", "none")
            expect(icon).to_have_css("background-color", "rgba(0, 0, 0, 0)")
            if mode != "default":
                check_still(main)


def main():
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
        try:
            for mode in ("default", "system", "launcher"):
                page = browser.new_page(offline=True)
                page.set_default_timeout(3000)
                try:
                    exercise(page, mode)
                    print(f"Plugins passed with {mode} motion settings")
                finally:
                    page.close()
        finally:
            browser.close()


if __name__ == "__main__":
    main()
