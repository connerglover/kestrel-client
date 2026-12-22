"""Walk through the glass preview offline and save a frame of each state."""
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import io
import sys

from PIL import Image
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "out" / "glass"


def light(value):
    value /= 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def luminance(color):
    return sum(w * light(v) for w, v in zip((0.2126, 0.7152, 0.0722), color))


def readable(page, spot, ink, alpha):
    """Contrast of partly transparent text with the painted glass at a blank spot."""
    page.wait_for_timeout(1200)
    x, y = page.locator(spot).evaluate("e => { const r=e.getBoundingClientRect(); return [r.right-6, r.bottom-6] }")
    image = Image.open(io.BytesIO(page.screenshot())).convert("RGB")
    ground = image.getpixel((int(x), int(y)))
    text = [i * alpha + v * (1 - alpha) for i, v in zip(ink, ground)]
    a, b = sorted((luminance(text), luminance(ground)))
    ratio = (b + 0.05) / (a + 0.05)
    assert ratio >= 4.5, f"Contrast {ratio:.2f} on {ground}"


def walk(browser, width, height, part):
    page = browser.new_page(viewport={"width": width, "height": height})
    problems, remote = [], []
    page.on("pageerror", lambda e: problems.append(str(e)))
    page.on("console", lambda m: problems.append(m.text) if m.type == "error" else None)
    page.on("request", lambda r: remote.append(r.url) if r.url.startswith("http") else None)
    page.goto((ROOT / "archive" / "prototypes" / "glass.html").as_uri())
    page.wait_for_function("window.Preview")
    assert not page.evaluate("document.documentElement.classList.contains('nogl')"), "WebGL 2 missing"

    def shot(name, wait=1500):
        page.wait_for_timeout(wait)
        page.screenshot(path=OUT / f"{width}-{name}.png")

    def focused():
        return page.evaluate("document.activeElement.innerText")

    def fits():
        gap = page.evaluate("""() => { const a=document.getElementById('panel').getBoundingClientRect(),
            b=document.getElementById('sel').getBoundingClientRect(); return [b.left-a.left, a.right-b.right] }""")
        assert all(abs(v - 8) < 1 for v in gap), f"Highlight does not fill its row: {gap}"

    def aligned():
        box = page.evaluate("""() => { const a=document.getElementById('slot').getBoundingClientRect(),
            b=document.getElementById('stage').getBoundingClientRect(); return [a.x-b.x,a.y-b.y,a.width-b.width,a.height-b.height] }""")
        assert all(abs(v) < 1 for v in box), box

    shot("home")
    if part == "launcher":
        readable(page, ".space.here h2", (255, 255, 255), 0.74)
        assert page.locator("#side input").count() == 0, "The sidebar should not edit anything"
        page.get_by_role("button", name="Bed Wars").click()
        shot("profile", 1200)
        page.get_by_role("button", name="Toggle sidebar").click()
        shot("folded", 800)
        aligned()
        page.keyboard.press("Control+s")
        page.wait_for_timeout(700)
        aligned()
        page.get_by_role("button", name="Plugins").click()
        page.locator("#page").get_by_label("Ping").uncheck()
        assert "Ping" not in page.locator(".space.here").inner_text()
        page.locator("#page").get_by_label("Ping").check()
        shot("plugins", 800)
        page.keyboard.press("Control+k")
        page.keyboard.type("light")
        shot("search", 500)
        page.keyboard.press("Enter")
        page.get_by_role("button", name="Settings").click()
        shot("light", 1200)
        readable(page, ".space.here h2", (26, 30, 43), 0.8)
        page.get_by_role("button", name="Home").click()
        shot("light-home", 900)
        aligned()
        page.mouse.move(0, 0)
        offset = page.evaluate("""() => document.querySelector('.space.here').getBoundingClientRect().left
            - document.querySelector('#nav').getBoundingClientRect().left""")
        assert abs(offset) < 1, f"Sidebar rows moved by {offset}px"
        page.wait_for_timeout(2200)
    else:
        page.locator("#play").click()
        shot("opening", 330)
        shot("title")
        assert focused() == "Singleplayer", focused()
        page.keyboard.press("ArrowDown")
        page.keyboard.press("ArrowUp")
        page.keyboard.press("Enter")
        shot("worlds", 1300)
        fits()
        assert focused().startswith("Valley"), focused()
        page.keyboard.press("Enter")
        shot("world")
        page.keyboard.press("Escape")
        shot("pause")
        fits()
        assert focused() == "Resume", focused()
        page.keyboard.press("ArrowDown")
        page.keyboard.press("Enter")
        page.wait_for_timeout(700)
        page.keyboard.press("Escape")
        page.wait_for_timeout(700)
        page.get_by_role("button", name="Save and quit to title").click()
        page.wait_for_timeout(900)
        page.keyboard.press("Escape")
        page.wait_for_timeout(3200)
        page.screenshot(path=OUT / f"{width}-returned.png")
        assert focused() == "Play", focused()
        aligned()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert page.evaluate("Preview.asleep()"), "The idle page is still drawing"
    assert not problems and not remote, (problems, remote)
    page.close()


def run(job):
    with sync_playwright() as p:
        browser = p.chromium.launch(channel="chromium", headless=True)
        walk(browser, *job)
        browser.close()
    return job


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    # Each half of the walk gets its own browser process, so they run side by side.
    sizes = ((1440, 900), (1280, 800), (720, 480))
    jobs = [(*size, part) for size in sizes for part in ("launcher", "game")]
    with ProcessPoolExecutor(max_workers=len(jobs)) as pool:
        for job in pool.map(run, jobs):
            print("passed", *job)


if __name__ == "__main__":
    sys.exit(main())
