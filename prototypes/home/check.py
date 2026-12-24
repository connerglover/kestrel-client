"""Walk through out/home/preview.html with the real mouse and keyboard and report mistakes.

usage: python -B prototypes/home/check.py [FOLDER FOR PICTURES]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

page_file = Path(__file__).parents[2] / "out/home/preview.html"
shots = Path(sys.argv[1]) if len(sys.argv) > 1 else None
bad = []
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chromium", args=["--enable-gpu", "--ignore-gpu-blocklist"])
    for width, height in ((1280, 720), (854, 480)):
        for calm in ("no-preference", "reduce"):
            page = browser.new_page(viewport={"width": width, "height": height}, reduced_motion=calm)
            page.on("pageerror", lambda e: bad.append(str(e)))
            page.on("request", lambda r: bad.append(r.url) if r.url.startswith("http") else None)
            page.goto(page_file.as_uri())
            page.wait_for_function("window.Kestrel?.ready", timeout=60000)

            def look(name, test="true"):
                page.wait_for_function("!Kestrel.S.busy")
                page.wait_for_timeout(1300)
                text = page.inner_text("#ui")
                if not page.evaluate(test) or any(w in text for w in ("undefined", "NaN", "[object", "\u00b7", "\u2192")):
                    bad.append(f"{width} {calm} {name}")
                over = page.evaluate("""() => { const r = [...document.querySelectorAll('.where,.places,.panel,.said')].filter(e => getComputedStyle(e).opacity > .5).map(e => e.getBoundingClientRect());
                    return r.some(a => a.left < 0 || a.top < 0 || a.right > innerWidth || a.bottom > innerHeight || r.some(b => a !== b && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom)); }""")
                if over:
                    bad.append(f"{width} {calm} {name}: something overlaps or leaves the window")
                if shots:
                    shots.mkdir(parents=True, exist_ok=True)
                    page.screenshot(path=shots / f"{width}-{calm[:2]}-{name}.png")

            look("home")
            page.keyboard.press("ArrowRight"); page.keyboard.press("ArrowRight")
            page.wait_for_timeout(200)
            look("two on", "Kestrel.S.at === 2")
            page.click("[data-do=worlds]"); look("worlds", "Kestrel.S.page === 'places'")
            page.click(".panel [data-v='0']"); page.wait_for_timeout(200)
            look("back at the first", "Kestrel.S.at === 0 && !Kestrel.S.page")
            page.click("header [data-do=you]"); look("you", "Kestrel.S.page === 'you'")
            page.click(".skin:nth-child(2)"); look("trying", "Kestrel.S.tried === 1 && Kestrel.S.worn === 0")
            page.keyboard.press("Escape"); look("not worn", "Kestrel.S.tried === 0")
            page.click("header [data-do=you]"); page.wait_for_function("!Kestrel.S.busy"); page.wait_for_timeout(1300); page.click(".skin:nth-child(2)")
            page.click("[data-do=wear]"); look("wearing", "Kestrel.S.worn === 1")
            page.fill("#who", "a b"); page.keyboard.press("Enter"); look("bad name", "Kestrel.S.told.startsWith('Names have')")
            page.click(".skin:nth-child(1)"); page.wait_for_timeout(700); page.click("[data-do=wear]")
            page.keyboard.press("Escape"); look("closed", "!Kestrel.S.page")
            page.click("header [data-do=settings]"); page.click("[data-v=night]"); look("night")
            page.click("[data-v=left]"); page.click("[data-do=close]"); look("closed again", "!Kestrel.S.page")
            page.click(".go"); page.wait_for_timeout(200); look("inside", "Kestrel.S.inside && !Kestrel.player.root.visible")
            page.keyboard.press("Escape"); page.wait_for_timeout(200)
            look("left", "!Kestrel.S.playing && Kestrel.player.root.visible")
            page.close()
    browser.close()
print("\n".join(dict.fromkeys(bad)) or "No mistakes")
sys.exit(bool(bad))
