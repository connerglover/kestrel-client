"""Walk through out/places/preview.html with the real mouse and keyboard and report mistakes.

usage: python -B prototypes/places/check.py [FOLDER FOR PICTURES]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

file = Path(__file__).parents[2] / "out/places/preview.html"
shots = Path(sys.argv[1]) if len(sys.argv) > 1 else None
bad = []
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chromium")
    for width, height in ((1280, 720), (854, 480), (728, 560), (380, 560)):
        page = browser.new_page(viewport={"width": width, "height": height})
        page.on("pageerror", lambda e: bad.append(str(e)))
        page.goto(file.as_uri())

        def look(name, test="true"):
            page.wait_for_timeout(450)
            text = page.inner_text("#game")
            if not page.evaluate(test) or any(w in text for w in ("undefined", "NaN", "[object", "\u00b7", "\u2192")):
                bad.append(f"{width} {name}")
            if page.evaluate("[...document.querySelectorAll('.bar,.tabs,aside,aside .btn')].some(e => { const r = e.getBoundingClientRect(); return r.left < 0 || r.right > innerWidth || e.scrollWidth > e.clientWidth + 1; })"):
                bad.append(f"{width} {name}: something is cut off")
            if page.evaluate("[...document.querySelectorAll('.box')].some(e => e.scrollHeight > e.clientHeight + 1)"):
                bad.append(f"{width} {name}: a box is squashed")
            if shots:
                shots.mkdir(parents=True, exist_ok=True)
                page.screenshot(path=shots / f"{width}-{name}.png")

        def do(name, value=None):
            page.click(f"[data-do={name}]" + (f"[data-v='{value}']" if value else "") + " >> nth=0")

        look("worlds", "!!document.querySelector('aside')")
        do("shut"); look("closed", "!document.querySelector('aside')")
        do("mode", "Creative"); look("creative", "document.querySelectorAll('.box').length === 2")
        do("mode", "All"); page.focus(".pick"); page.keyboard.press("ArrowRight"); page.keyboard.press("Enter")
        look("keys", "S.at.worlds === 'b'")
        do("delete"); look("deleted", "D.worlds.length === 4"); do("undo"); look("undone", "D.worlds[1].id === 'b'")
        do("pick", "b"); do("delete"); do("deleted"); look("trash", "S.deleted"); do("restore", "b"); look("restored", "D.worlds.length === 5 && !S.deleted")
        page.fill("#find", "mesa"); look("search", "document.querySelectorAll('.box').length === 1"); page.fill("#find", "")
        if page.query_selector("aside"): do("shut")
        do("tab", "servers"); look("servers", "document.querySelectorAll('.box').length === 4")
        do("pick", "f"); look("server", "!!document.querySelector('.motd')")
        do("edit"); look("edit"); do("packs", "Never"); page.fill("#name", "Frost"); page.keyboard.press("Enter")
        look("saved", "D.servers[0].name === 'Frost' && D.servers[0].packs === 'Never'"); do("shut")
        page.fill("#find", "play.example.net"); look("address"); do("add"); do("save"); look("added", "D.servers.length === 5")
        page.close()
    browser.close()
print("\n".join(dict.fromkeys(bad)) or "No mistakes")
sys.exit(bool(bad))
