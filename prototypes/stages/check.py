"""Open every screen of the preview at two sizes and report mistakes.

usage: python -B prototypes/stages/check.py [FOLDER FOR PICTURES]
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

page_file = Path(__file__).parents[2] / "out/stages/preview.html"
shots = Path(sys.argv[1]) if len(sys.argv) > 1 else None
bad, count = [], 0
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chromium")
    for width in (1260, 728):
        page = browser.new_page(viewport={"width": width, "height": 860})
        page.on("pageerror", lambda e: bad.append(str(e)))
        page.on("request", lambda r: bad.append(r.url) if r.url.startswith("http") else None)
        page.goto(page_file.as_uri())
        for stage in range(1, 9):
            total = page.evaluate(f"Check.JUMPS[{stage}].length")
            for at in range(total):
                name = page.evaluate(f"Check.S.light=Check.S.calm=false,Check.S.stage={stage},Check.A.jump({at}),Check.draw(),Check.JUMPS[{stage}][{at}][0]")
                page.wait_for_timeout(30)
                text = page.inner_text("#app")
                wrong = [w for w in ("undefined", "NaN", "[object", "\u00b7", "\u2192") if w in text]
                wide = page.evaluate("[...document.querySelectorAll('.page,.dialog')].filter(e=>e.scrollWidth>e.clientWidth+1).length")
                if wrong or wide:
                    bad.append(f"{width} {stage} {name}: {wrong} {'too wide' if wide else ''}")
                if shots:
                    shots.mkdir(parents=True, exist_ok=True)
                    page.wait_for_timeout(350)
                    page.locator(".k").screenshot(path=shots / f"{width}-{stage}-{at:02}.png")
                buttons = page.locator("#app [data-do]").count()
                for b in range(buttons):
                    page.evaluate(f"Check.S.stage={stage},Check.A.jump({at}),Check.draw(),document.querySelectorAll('#app [data-do]')[{b}]?.click()")
                    count += 1
    browser.close()
print(count, "presses")
print("\n".join(dict.fromkeys(bad)) or "No mistakes")
sys.exit(bool(bad))
