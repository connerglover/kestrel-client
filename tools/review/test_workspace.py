"""Smoke-test the local launcher draft or a single-file export in offline Chromium."""
import argparse
import re
from base64 import b64encode
from hashlib import sha256
from pathlib import Path
from urllib.parse import urldefrag

from playwright.sync_api import expect, sync_playwright

SOURCE = Path(__file__).resolve().parents[2] / "archive" / "prototypes" / "workspace.html"
# Distinguish each destination from an empty shell with the same toolbar.
ROUTES = {
    "home": "Play", "welcome": "Choose your look", "accounts": "Add account",
    "profiles": "New profile", "hud": "Done", "title": "Back to launcher",
    "worlds": "Create world", "servers": "Add server", "world": "Pause",
    "pause": "Resume", "quick": "Edit HUD", "settings": "After launch",
    "video": "Shader pack", "themes": "Accent color", "packs": "Active packs",
    "controls": "Mouse sensitivity", "audio": "Output device", "profiler": "Sample trace",
    "author": "Video Settings layout", "plugins": "Add plugin", "sources": "Add source",
    "files": "Data directory", "migration": "Choose a location", "backups": "Back up now",
    "updates": "Check now", "firewall": "Review plugin access",
    "expert": "Before you continue", "recovery": "Emergency lockdown",
}


def button(scope, name):
    return scope.get_by_role("button", name=name, exact=True)


def route(page, name):
    main = page.locator("#main")
    expect(main).to_have_attribute("data-route", name)
    expect(main).to_be_in_viewport()
    return main


def scan_routes(page, url):
    names = set(page.evaluate("Object.keys(window.K.views)"))
    if missing := ROUTES.keys() - names:
        raise AssertionError(f"Missing routes {sorted(missing)}")
    problems = []
    for name in sorted(names):
        # The draft reads the fragment at startup. Changing just the hash
        # on an open page would keep the previous screen mounted.
        page.goto("about:blank")
        page.goto(f"{url}#{name}")
        main = route(page, name)
        overflow = page.evaluate("""async () => {
          await document.fonts.ready
          return [...document.querySelectorAll('html,body,#app,#main,#ws-bar,#ws-nav')]
            .filter(el => el.scrollWidth > el.clientWidth + 1)
            .map(el => [el.id || el.tagName, el.scrollWidth, el.clientWidth])
        }""")
        if overflow:
            problems.append(f"{name} horizontal overflow {overflow}")
        if name == "hud":
            expect(page.frame_locator("#kh-frame").locator("#done")).to_be_in_viewport()
        else:
            text = " ".join(main.inner_text().lower().split())
            if (text in ("", "in progress") or ROUTES.get(name, "").lower() not in text
                    or not main.locator("button:visible, input:visible, select:visible").count()):
                problems.append(f"{name} missing content or controls")
    if problems:
        raise AssertionError("\n".join(problems))
    return len(names)


def expect_palette(page, palette, frame, accent):
    root = page.locator("html")
    expect(root).to_have_attribute("data-palette", palette)
    expect(root).to_have_attribute("data-frame", frame)
    expect(root).to_have_css("--accent", accent)
    red, green, blue = bytes.fromhex(accent[1:])
    expect(page.locator("#ws-play")).to_have_css("background-color", f"rgb({red}, {green}, {blue})")


def check_slate_contrast(page, frame):
    # One palette fixture exercises both the Rust style adapter and the HTML
    # controls. Read the controls' resolved colors, including Play foreground.
    fixture = Path(__file__).with_name(f"slate-{frame}.kss").read_text(encoding="utf-8")
    colors = dict(re.findall(r"--([a-z-]+):\s*#([0-9a-f]{6}(?:[0-9a-f]{2})?);", fixture))
    page.mouse.move(1, 1)
    pins = "#ws-nav .ws-pins .ws-link"
    for token, selector, prop in [
        ("canvas", "#app", "background-color"),
        ("paper", ".ws-home", "background-color"),
        ("chrome", ".ws-home", "color"),
        ("quiet", "#ws-bar button[data-history='1']", "color"),
        ("accent", "#ws-play", "background-color"),
        ("on-accent", "#ws-play", "color"),
        ("chrome", "#ws-nav .ws-group .is-here", "color"),
        ("active", "#ws-nav .ws-group .is-here", "background-color"),
        ("quiet", pins, "color"),
        ("glass", pins, "background-color"),
        ("glass", "#ws-search", "background-color"),
        ("soft", "#ws-search", "color"),
        ("rim", "#ws-search", "border-top-color"),
    ]:
        r, g, b, *alpha = bytes.fromhex(colors[token])
        css = f"rgb({r}, {g}, {b})"
        if alpha:
            css = f"rgba({r}, {g}, {b}, {round(alpha[0] / 255, 3)})"
        controls = page.locator(selector)
        expect(controls).to_have_count(3 if selector == pins else 1)
        for control in controls.all():
            expect(control).to_have_css(prop, css)
    expect(page.locator("#ws-bar button[data-history='1']")).to_have_css("opacity", "0.34")

    # Sample the actual paint in the left padding. Search and Customize
    # have translucent backgrounds over the launcher frame.
    for selector in ("#ws-search", "#ws-customize", "#ws-play"):
        control = page.locator(selector)
        expect(control).to_be_in_viewport(ratio=1)
        png = control.screenshot(scale="css", animations="disabled")
        ratio, background = control.evaluate("""async (el, data) => {
          const bytes = Uint8Array.from(atob(data), c => c.charCodeAt(0))
          const image = await createImageBitmap(new Blob([bytes], {type:'image/png'}))
          const ctx = document.createElement('canvas').getContext('2d')
          ctx.drawImage(image, -5, -Math.floor(image.height / 2))
          image.close()
          const pixel = () => [...ctx.getImageData(0,0,1,1).data].slice(0,3)
          function luminance(rgb) {
            const [r,g,b] = rgb.map(c => c/255).map(v =>
              v <= 0.04045 ? v/12.92 : ((v+0.055)/1.055)**2.4)
            return .2126*r + .7152*g + .0722*b
          }
          const background = pixel()
          const bg = luminance(background)
          ctx.fillStyle = getComputedStyle(el).color
          ctx.fillRect(0,0,1,1)
          const fg = luminance(pixel())
          return [(Math.max(fg,bg)+0.05)/(Math.min(fg,bg)+0.05), background]
        }""", b64encode(png).decode("ascii"))
        assert ratio >= 4.5, f"{selector} contrast fell to {ratio:.2f}"
        if selector == "#ws-customize":
            assert max(background) - min(background) <= 8, f"Tinted Slate toolbar {background}"
            assert (max(background) < 128) == (frame == "dark"), f"Wrong {frame} paint {background}"


def customize(page):
    root = page.locator("html")
    trigger = page.locator("#ws-customize")
    dialog = page.get_by_role("dialog", name="Customize")
    hex_value = dialog.get_by_label("Accent hex")

    def select(name):
        dialog.get_by_role("radio", name=name, exact=True).check()

    trigger.click()
    expect(dialog.get_by_role("radio", name="Slate", exact=True)).to_be_checked()
    expect(hex_value).to_have_value("#83DBAA")
    select("Light")
    expect_palette(page, "slate", "light", "#08603c")
    expect(hex_value).to_have_value("#08603C")
    button(dialog, "Apply").click()
    expect(dialog).to_be_hidden()
    check_slate_contrast(page, "light")

    # The setup editor and Customize offer the same backgrounds. An explicit
    # Dusk choice keeps its purple tint on the launcher and game menu.
    trigger.click()
    for scene in ("Graphite", "Dusk", "Alpenglow", "Valley"):
        select(scene)
        expect(page.locator("html")).to_have_attribute("data-scenery", scene.lower())
        tint = page.locator(".ws-hero").evaluate("e=>getComputedStyle(e,'::after').filter")
        assert tint == ("none" if scene in ("Dusk", "Graphite") else "grayscale(0.82)")
    button(dialog, "Cancel").click()
    expect(page.locator("html")).to_have_attribute("data-scenery", "alpenglow")

    # Keep the same muted artwork on both sides of the launcher handoff.
    # The sample world itself is deliberately outside the menu theme.
    for background in ("Alpenglow", "Valley"):
        trigger.click()
        select(background)
        button(dialog, "Apply").click()
        page.locator("#ws-play").click()
        title = route(page, "title")
        expect(title.locator(".play")).to_have_css("background-blend-mode", "normal, luminosity")
        button(title, "Multiplayer").click()
        servers = route(page, "servers")
        expect(servers.locator(".play")).to_have_css("background-blend-mode", "normal, luminosity")
        page.keyboard.press("Escape")
        route(page, "title")
        page.keyboard.press("Escape")
        route(page, "home")

    trigger.click()
    select("Dark")
    expect_palette(page, "slate", "dark", "#83dbaa")
    expect(hex_value).to_have_value("#83DBAA")
    select("Twilight")
    button(dialog, "Apply").click()
    expect(dialog).to_be_hidden()
    page.reload()
    route(page, "home")
    expect_palette(page, "custom", "dark", "#c1b8ff")
    trigger.click()
    expect(dialog.get_by_role("radio", name="Twilight")).to_be_checked()
    button(dialog, "Reset").click()
    expect_palette(page, "slate", "dark", "#83dbaa")
    expect(dialog.get_by_role("radio", name="Slate", exact=True)).to_be_checked()
    expect(hex_value).to_have_value("#83DBAA")
    button(dialog, "Cancel").click()
    expect_palette(page, "custom", "dark", "#c1b8ff")
    expect(trigger).to_be_focused()

    page.reload()
    route(page, "home")
    trigger.click()
    expect(dialog.get_by_role("radio", name="Twilight")).to_be_checked()
    expect(hex_value).to_have_value("#C1B8FF")
    select("Light")
    select("Forest")
    hex_value.fill("#ec7609")
    expect_palette(page, "custom", "light", "#ec7609")
    button(dialog, "Cancel").click()
    expect(root).to_have_attribute("data-frame", "dark")
    expect(trigger).to_be_focused()
    trigger.click()
    expect(dialog.get_by_role("radio", name="Twilight")).to_be_checked()
    select("Light")
    select("Glacier")
    select("Valley")
    hex_value.fill("zzz")
    button(dialog, "Apply").click()
    expect(hex_value).to_be_focused()
    hex_value.fill("A4D5F0")
    button(dialog, "Apply").click()
    expect(dialog).to_be_hidden()
    page.reload()
    route(page, "home")
    expect_palette(page, "custom", "light", "#a4d5f0")
    expect(root).to_have_attribute("data-scenery", "valley")
    trigger.click()
    expect(hex_value).to_have_value("#A4D5F0")
    for name in ("Light", "Glacier", "Valley"):
        expect(dialog.get_by_role("radio", name=name, exact=True)).to_be_checked()
    page.keyboard.press("Escape")
    expect(trigger).to_be_focused()


def setup_accent(page):
    trigger = page.locator("#ws-customize")
    dialog = page.get_by_role("dialog", name="Customize")

    def edit():
        trigger.click()
        button(dialog, "Edit look").click()
        return page.locator("#setupHex")

    # A deliberately entered color can match the current palette default.
    field = edit()
    field.fill("#FEDCBA")
    field.fill("#83DBAA")
    page.locator('[data-action="finish"]').click()
    page.reload()
    trigger.click()
    dialog.get_by_role("radio", name="Light", exact=True).check()
    button(dialog, "Apply").click()
    page.reload()
    expect_palette(page, "slate", "light", "#83dbaa")

    # A reset must clear the setup editor's previous custom swatch as well.
    edit().fill("#FEDCBA")
    page.locator('[data-action="finish"]').click()
    trigger.click()
    button(dialog, "Reset").click()
    button(dialog, "Apply").click()
    page.reload()
    expect_palette(page, "slate", "dark", "#83dbaa")
    expect(edit()).to_have_value("#83DBAA")
    swatches = page.locator(".ksetup-palette")
    expect(swatches.locator('[aria-checked="true"]')).to_have_attribute("data-color", "#83dbaa")
    expect(swatches.locator('[data-color="#fedcba"]')).to_have_count(0)
    page.locator('[data-action="finish"]').click()
    trigger.click()
    dialog.get_by_role("radio", name="Light", exact=True).check()
    expect_palette(page, "slate", "light", "#08603c")
    button(dialog, "Cancel").click()


def keyboard_launch(page):
    profile = page.locator("#pickProfile")
    expect(profile).to_be_focused()
    page.keyboard.press("Control+k")
    query = page.get_by_role("combobox", name="Search pages and actions")
    expect(query).to_be_focused()
    query.fill("palette")
    expect(page.locator("#cmd-appearance")).to_be_visible()
    query.fill("play")
    page.keyboard.press("Enter")
    title = route(page, "title")
    expect(button(title, "Singleplayer")).to_be_focused()
    expect(page.locator("html")).to_have_css("--accent", "#a4d5f0")
    page.keyboard.press("Escape")
    route(page, "home")
    expect(page.locator("#ws-play")).to_be_focused()


def resize_launcher(page):
    for width, height in ((1280, 800), (720, 480), (1280, 800)):
        page.set_viewport_size({"width": width, "height": height})
        nav = page.locator("#ws-nav")
        expect(page.locator("html")).to_have_attribute("data-rail", "compact" if width == 720 else "open")
        links = nav.locator(".ws-group .ws-link") if width == 720 else nav.locator(".ws-pins .ws-link")
        expect(links).to_have_count(10 if width == 720 else 3)
        for link in links.all():
            label = link.locator("small")
            expect(label).to_be_in_viewport(ratio=1)
            link.hover()
            expect(page.locator("#tooltip")).to_be_hidden()
        page.locator("#ws-customize").click()
        dialog = page.locator("#kt-customize")
        expect(dialog.get_by_role("switch")).to_be_in_viewport(ratio=1)
        page.keyboard.press("Escape")


def commands_and_hud(page):
    search = page.locator("#ws-search")
    query = page.get_by_role("combobox", name="Search pages and actions")
    search.click()
    expect(query).to_be_focused()
    query.fill("no-such-destination")
    expect(page.get_by_text("No matches.", exact=False)).to_be_visible()
    query.fill("Audio")
    page.keyboard.press("Enter")
    route(page, "audio")
    bar = page.locator("#ws-bar")
    for action, target in [("Back", "home"), ("Forward", "audio"), ("Back", "home")]:
        button(bar, action).click()
        route(page, target)

    def open_hud():
        page.keyboard.press("Control+k")
        expect(query).to_be_focused()
        query.fill("HUD editor")
        page.keyboard.press("Enter")
        route(page, "hud")
        return page.frame_locator("#kh-frame")

    editor = open_hud()
    expect(editor.locator("#profile")).to_have_value("Minimal")
    editor.locator("#themes").click()
    button(editor, "Apply Glacier").click()
    editor.locator("#done").click()
    route(page, "home")
    editor = open_hud()
    expect(editor.locator("#fps")).to_have_css("color", "rgb(183, 255, 255)")
    editor.locator("#done").click()
    route(page, "home")


def play_and_return(page):
    page.locator("#ws-play").click()
    title = route(page, "title")
    expect(title.get_by_role("combobox", name="Play profile")).to_have_value("Minimal")
    button(title, "Singleplayer").click()
    button(route(page, "worlds"), "Play Pine Ridge").click()
    scene = route(page, "world")
    expect(scene.get_by_text("Pine Ridge", exact=True)).to_be_in_viewport()
    page.keyboard.press("ShiftRight")
    route(page, "quick")
    page.keyboard.press("Escape")
    route(page, "world")
    page.keyboard.press("Escape")
    button(route(page, "pause"), "Save and quit to title").click()
    button(route(page, "title"), "Back to launcher").click()
    route(page, "home")
    expect(page.locator("#pickProfile")).to_have_value("Minimal")


def profile_and_plugin_scope(page):
    nav = page.locator("#ws-nav")
    button(nav, "Profiles").click()
    profiles = route(page, "profiles")
    button(profiles, "Duplicate Competitive").click()
    form = page.locator("#sp-form")
    alias = form.locator('[name="alias"]')
    alias.fill("x" * 29)
    button(form, "Create profile").click()
    expect(alias).to_have_value("x" * 29)
    expect(alias).to_have_attribute("aria-invalid", "true")
    alias.fill("Solo 01")
    form.locator('[name="player"]').select_option("Finch")
    button(form, "New folder").click()
    form.locator('[name="child"]').fill("Training")
    button(form, "Create profile").click()
    solo = profiles.locator(".sp-entry").filter(has_text="Solo 01")
    button(solo, "Select").click()
    button(profiles.locator(".sp-path"), "Profiles").click()
    active = profiles.locator(".sp-active")
    expect(active).to_contain_text("Profiles / Training")
    active.click()
    expect(solo.locator("h3")).to_be_focused()
    button(solo, "Share").click()
    page.locator("#sp-preview").click()
    expect(page.locator(".sp-share")).to_contain_text("Clicks shown with CPS")
    button(page.locator(".sp-share"), "Done").click()
    button(profiles, "Edit HUD").click()
    editor = page.frame_locator("#kh-frame")
    expect(editor.locator("#profile")).to_have_value("Solo 01")
    editor.locator("#themes").click()
    button(editor, "Apply Glacier").click()
    # Saving a second layout in Preview must keep this copy bound until Done.
    if not editor.locator("#profile").is_visible():
        editor.locator("#toggle-layers").click()
    editor.locator("#profile").select_option("Minimal")
    editor.locator("#preview").click()
    editor.locator("#savePreview").click()
    editor.locator("#resume").click()
    editor.locator("#profile").select_option("Solo 01")
    editor.locator("#done").click()
    expect(active).to_contain_text("Solo 01")
    expect(solo).to_contain_text("Finch")
    page.reload()
    expect(page.locator("#pickProfile")).to_have_value("Solo 01")
    button(nav, "Profiles").click()
    expect(active).to_contain_text("Solo 01")
    active.click()
    expect(solo).to_contain_text("Finch")
    button(profiles, "Edit HUD").click()
    expect(editor.locator("#fps")).to_have_css("color", "rgb(183, 255, 255)")
    editor.locator("#done").click()
    button(profiles.locator(".sp-path"), "Profiles").click()
    original = profiles.locator(".sp-entry").filter(has_text="Competitive")
    button(original, "Select").click()
    button(profiles, "Edit HUD").click()
    expect(editor.locator("#fps")).to_have_css("color", "rgb(255, 255, 255)")
    editor.locator("#done").click()
    minimal = profiles.locator(".sp-entry").filter(has_text="Minimal")
    expect(minimal).to_contain_text("Robin")
    long_name = "Practice with keys + clicks"
    button(profiles, "Duplicate Competitive").click()
    alias.fill(long_name)
    button(form, "Create profile").click()
    for suffix in (" copy", " copy 2"):
        button(profiles, "Duplicate " + long_name).click()
        expect(alias).to_have_attribute("aria-invalid", "false")
        suggested = alias.input_value()
        assert suggested == "Practice with keys" + suffix
        button(form, "Create profile").click()
        expect(profiles.get_by_role("heading", name=suggested, exact=True)).to_be_visible()
    copy = profiles.locator(".sp-entry").filter(has_text=suggested)
    button(copy, "Select").click()
    button(profiles, "Edit HUD").click()
    expect(editor.locator("#profile")).to_have_value(suggested)
    if not editor.locator("#profile").is_visible():
        editor.locator("#toggle-layers").click()
    label = editor.locator(".named-profile span")
    for name in (suggested, "Minimal", suggested):
        editor.locator("#profile").select_option(name)
        expect(label).to_have_text(name)
        expect(label).to_be_in_viewport(ratio=1)
        assert label.evaluate("el => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight")
    editor.locator("#done").click()
    button(minimal, "Select").click()
    button(nav, "Plugins").click()
    switch = page.get_by_role("switch", name="Frame counter", exact=True)
    expect(switch).to_be_checked()
    switch.click()
    for label in ("Permissions", "Updates"):
        expect(button(page.locator("#main"), label)).to_be_in_viewport(ratio=1)
    button(nav, "Profiles").click()
    button(profiles, "Edit HUD").click()
    expect(editor.locator("#profile")).to_have_value("Minimal")
    editor.locator("#fps").click()
    page.keyboard.press("Enter")
    expect(editor.locator("#x")).to_be_focused()
    original = editor.locator("#fps").bounding_box()
    editor.locator("#preview").click()
    expect(editor.locator("#fps")).to_be_hidden()
    if page.viewport_size["width"] == 720:
        page.set_viewport_size(dict(width=1280, height=800))
        expect(editor.locator("#compactHide")).to_be_hidden()
        page.set_viewport_size(dict(width=720, height=480))
    reason = editor.locator("#resume span")
    expect(reason).to_contain_text("off in Plugins")
    expect(reason).to_be_in_viewport(ratio=1)
    editor.locator("#resume").click()
    expect(editor.locator("#fps")).to_be_visible()
    expect(editor.locator("#fit")).to_be_hidden()
    expect(editor.locator("#title")).not_to_contain_text("Fit to window")
    assert editor.locator("#fps").bounding_box() == original
    expect(editor.locator("#hint").get_by_text("Sample FPS")).to_be_visible()
    editor.locator("#done").click()
    button(nav, "Plugins").click()
    switch.click()
    page.keyboard.press("Control+k")
    page.get_by_role("combobox", name="Search pages and actions").fill("HUD editor")
    page.keyboard.press("Enter")
    expect(editor.locator("body")).to_have_js_property("inert", False)
    editor.locator("#done").click()
    route(page, "plugins")
    expect(page.locator("#main .kl-confirm")).to_have_text("HUD saved in this preview")
    expect(page.locator("#status")).to_be_hidden()
    expect(button(page.locator("#main"), "Updates")).to_be_in_viewport(ratio=1)
    button(nav, "Profiles").click()
    button(profiles, "Edit HUD").click()
    editor.locator("#preview").click()
    expect(editor.locator("#fps")).to_be_visible()
    expect(reason).to_have_text("Sample FPS")
    editor.locator("#resume").click()
    editor.locator("#done").click()
    button(nav, "Home").click()
    expect(page.locator("#pickProfile")).to_have_value("Minimal")


def account_assignments(page):
    nav = page.locator("#ws-nav")
    profile = page.locator("#pickProfile")
    dialog = page.get_by_role("dialog")
    name = dialog.get_by_role("textbox", name="Sample player")
    temporary = dialog.get_by_role("checkbox", name="Session only")
    expect(profile).to_have_value("Minimal")
    button(nav, "Accounts").click()
    accounts = route(page, "accounts")

    def player(label):
        return accounts.get_by_role("group", name=label, exact=True)

    def selected(label, setup="Minimal"):
        expect(player(label).get_by_text("Selected", exact=True)).to_be_visible()
        expect(player(label)).to_contain_text(setup)

    selected("Robin")
    button(player("Finch"), "Switch").click()
    selected("Finch")
    expect(player("Robin")).to_contain_text("Competitive")
    expect(player("Robin")).not_to_contain_text("Minimal")

    button(accounts, "Add account").click()
    name.fill(" fInCh ")
    temporary.check()
    button(dialog, "Add player").click()
    expect(name).to_have_attribute("aria-invalid", "true")
    expect(name).to_be_focused()
    expect(dialog.get_by_role("alert")).to_contain_text("already in use")
    expect(temporary).to_be_checked()
    name.fill("Swift")
    expect(dialog.get_by_role("alert")).to_be_hidden()
    button(dialog, "Add player").click()
    expect(button(player("Swift"), "Switch")).to_be_focused()
    expect(player("Swift")).to_contain_text("Session only")
    selected("Finch")
    button(player("Swift"), "Switch").click()
    selected("Swift")
    button(accounts, "Remove Swift").click()
    expect(dialog).to_contain_text("Minimal")
    replacement = dialog.get_by_role("combobox", name="Replace with")
    expect(replacement).to_have_value("Finch")
    replacement.select_option(label="Robin")
    button(dialog, "Cancel").click()
    selected("Swift")
    expect(player("Robin")).not_to_contain_text("Minimal")

    # Adding a second temporary player must not persist the first one.
    button(accounts, "Add account").click()
    name.fill("Kite")
    temporary.check()
    button(dialog, "Add player").click()
    expect(player("Kite")).to_contain_text("Session only")
    saved = page.evaluate("JSON.parse(localStorage.getItem('kestrel-workspace-v1'))")
    assert saved["account"] == saved["bindingsByProfile"]["Minimal"] == "Finch"
    for label in ("Swift", "Kite"):
        assert label not in saved["accounts"] and label not in saved["bindingsByProfile"].values()
    page.reload()
    expect(profile).to_have_value("Minimal")
    button(nav, "Accounts").click()
    for label in ("Swift", "Kite"):
        expect(player(label)).to_have_count(0)
    selected("Finch")

    # Replacing a saved player underneath a temporary selection must affect
    # only the next visit. Cancel must preserve both layers of the choice.
    button(nav, "Home").click()
    profile.select_option("Competitive")
    button(nav, "Accounts").click()
    button(accounts, "Add account").click()
    name.fill("Falcon")
    button(dialog, "Add player").click()
    button(player("Falcon"), "Switch").click()
    selected("Falcon", "Competitive")
    expect(player("Finch")).to_contain_text("Minimal")
    after_reload = dialog.get_by_role("combobox", name="After reload", exact=True)
    for action, restored in (("Cancel", "Falcon"), ("Remove", "Finch")):
        button(accounts, "Add account").click()
        name.fill("Wren")
        temporary.check()
        button(dialog, "Add player").click()
        button(player("Wren"), "Switch").click()
        selected("Wren", "Competitive")
        expect(player("Falcon")).to_contain_text("After reload: Competitive")
        button(accounts, "Remove Finch").click()
        expect(replacement.get_by_role("option", name="Wren")).to_have_count(0)
        expect(replacement.get_by_role("option", name="Robin")).to_have_count(1)
        expect(dialog).to_contain_text("Choose a saved player")
        button(dialog, "Cancel").click()
        button(accounts, "Remove Falcon").click()
        expect(dialog).to_contain_text("Competitive")
        expect(after_reload.get_by_role("option", name="Wren")).to_have_count(0)
        after_reload.select_option(label="Finch")
        button(dialog, action).click()
        selected("Wren", "Competitive")
        expect(player(restored)).to_contain_text("After reload: Competitive")
        page.reload()
        expect(profile).to_have_value("Competitive")
        button(nav, "Accounts").click()
        selected(restored, "Competitive")
        expect(player("Wren")).to_have_count(0)
        expect(player("Finch")).to_contain_text("Minimal")
    expect(player("Falcon")).to_have_count(0)
    button(player("Robin"), "Switch").click()
    button(nav, "Home").click()
    profile.select_option("Minimal")
    button(nav, "Accounts").click()
    selected("Finch")

    # Replace the active player explicitly, then revisit both setups.
    button(accounts, "Add account").click()
    name.fill("Lark")
    expect(temporary).not_to_be_checked()
    button(dialog, "Add player").click()
    button(accounts, "Remove Finch").click()
    expect(dialog).to_contain_text("Minimal")
    replacement.select_option(label="Lark")
    button(dialog, "Remove").click()
    selected("Lark")
    expect(player("Lark").get_by_role("heading")).to_be_focused()
    expect(player("Finch")).to_have_count(0)
    page.reload()
    expect(profile).to_have_value("Minimal")
    button(nav, "Accounts").click()
    selected("Lark")
    expect(player("Finch")).to_have_count(0)
    button(nav, "Home").click()
    profile.select_option("Competitive")
    button(nav, "Accounts").click()
    expect(player("Robin").get_by_text("Selected", exact=True)).to_be_visible()
    expect(player("Lark")).to_contain_text("Minimal")
    button(nav, "Home").click()
    profile.select_option("Minimal")


def reopen_look(page, url):
    page.goto(url + "#welcome")
    page.locator('[data-action="custom"]').click()
    def field(name):
        return page.locator(f'[data-pref="setup{name}"]')
    field("Wallpaper").select_option("Dusk")
    field("Profile").select_option("Minimal")
    for choice in ("Buttons only", "Hidden", "Buttons only"):
        field("Mouse").select_option(choice)
    for command in (None, "Edit look", "Edit game menus"):
        page.locator('[data-action="finish"]').click()
        if command is None:
            page.locator("#ws-customize").click()
            button(page, "Edit look").click()
        else:
            page.keyboard.press("Control+k")
            page.get_by_role("combobox", name="Search pages and actions").fill(command)
            page.keyboard.press("Enter")
        expect(field("Profile")).to_have_value("Minimal")
        expect(field("Wallpaper")).to_have_value("Dusk")
        expect(field("Mouse")).to_have_value("Buttons only")
        expect(page.locator(".kcustom select").first).to_be_focused()
        expect(page.locator('[data-action="finish"]')).to_be_in_viewport(ratio=1)


def exercise(browser, path, width, height):
    page = browser.new_page(offline=True, reduced_motion="reduce", viewport=dict(width=width, height=height))
    page.set_default_timeout(4000)
    errors = set()
    url = path.as_uri()

    def request(req):
        if req.url.startswith(("http:", "https:", "ws:", "wss:")):
            errors.add("Unexpected network request")
        if path != SOURCE and req.url.startswith("file:") and urldefrag(req.url).url != url:
            errors.add(f"Single-file preview requested {req.url[:180]}")

    page.on("request", request)
    page.on("pageerror", lambda error: errors.add(str(error)[:220]))
    page.on("console", lambda msg: errors.add(msg.text[:220]) if msg.type == "error" else None)
    try:
        page.goto(url)
        route(page, "home")
        expect_palette(page, "slate", "dark", "#83dbaa")
        expect(page.locator("html")).to_have_attribute("data-scenery", "alpenglow")
        check_slate_contrast(page, "dark")
        if width == 1280:
            resize_launcher(page)
        # Exercise the untouched second layout while it has no prior selection.
        profile_and_plugin_scope(page)
        page.locator("#pickProfile").select_option("Competitive")
        page.locator("#pickProfile").select_option("Minimal")
        customize(page)
        page.locator("#pickProfile").focus()
        keyboard_launch(page)
        expect(page.locator("#pickProfile")).to_have_value("Minimal")
        commands_and_hud(page)
        play_and_return(page)
        account_assignments(page)
        count = scan_routes(page, url)
        page.evaluate("localStorage.clear()")
        page.goto("about:blank")
        page.goto(url)
        setup_accent(page)
        page.evaluate("localStorage.clear()")
        page.goto("about:blank")
        reopen_look(page, url)
        if errors:
            raise AssertionError(sorted(errors))
        print(f"{width}x{height} passed {count} routes, profile, accounts, Customize, search, history, HUD and offline scene")
    finally:
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, nargs="?", default=SOURCE)
    path = parser.parse_args().path.resolve(strict=True)
    digest = sha256(path.read_bytes()).hexdigest() if path != SOURCE else None
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel="chromium", headless=True)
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
