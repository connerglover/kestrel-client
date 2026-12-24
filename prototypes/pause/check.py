"""Walk through out/pause/preview.html with the real mouse and keyboard and report mistakes.

usage: python -B prototypes/pause/check.py [FOLDER FOR PICTURES]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

file = Path(__file__).parents[2] / "out/pause/preview.html"
shots = Path(sys.argv[1]) if len(sys.argv) > 1 else None
bad = []
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chromium")
    for width, height in ((1280, 720), (854, 480), (728, 640), (380, 900)):
        page = browser.new_page(viewport={"width": width, "height": height})
        page.on("pageerror", lambda e: bad.append(str(e)))
        page.goto(file.as_uri())

        def look(name, test="true"):
            page.wait_for_timeout(400)
            if not page.evaluate(test) or any(w in page.inner_text("#game") for w in ("undefined", "NaN", "\u00b7", "\u2192")):
                bad.append(f"{width} {name}")
            over = page.evaluate("[...document.querySelectorAll('.w')].filter(e => e.scrollHeight > e.clientHeight + 1 || e.scrollWidth > e.clientWidth + 1).map(e => e.dataset.id)")
            if over:
                bad.append(f"{width} {name}: too full: {over}")
            if shots:
                shots.mkdir(parents=True, exist_ok=True)
                page.screenshot(path=shots / f"{width}-{name}.png")

        look("paused")
        page.click("[data-do=play]"); look("stopped", "!M.playing")
        page.click("[data-do=skip][data-v='1']"); look("next", "APPS[0].at === 1")
        page.click("[data-do=app][data-v='1']"); look("app", "M.app === 1")
        page.click("[data-do=edit]"); look("edit", "S.edit")
        page.focus("[data-id=clock]"); page.keyboard.press("ArrowRight"); look("moved", "S.list[2][0] === 'clock'")
        page.keyboard.press("ArrowLeft")
        a, b = page.locator("[data-id=clock]").bounding_box(), page.locator("[data-id=session]").bounding_box()
        page.mouse.move(a["x"] + 20, a["y"] + 60); page.mouse.down(); page.mouse.move(b["x"] + b["width"] * .7, b["y"] + 70, steps=8); page.mouse.up()
        look("dragged", "S.list.findIndex(w => w[0] === 'clock') > S.list.findIndex(w => w[0] === 'session')")
        for one in ("notes", "timer", "shots", "place", "tasks"):
            page.click(f"[data-do=add][data-v={one}]")
        page.click("[data-do=own]"); look("own"); page.click("[data-do=own]")
        page.click("[data-do=size][data-v=media]"); look("small player", "S.list.find(w => w[0] === 'media')[1] === 'wide'")
        page.keyboard.press("Escape"); look("all", "!S.edit && S.list.length === 10")
        page.close()
    browser.close()
print("\n".join(dict.fromkeys(bad)) or "No mistakes")
sys.exit(bool(bad))
