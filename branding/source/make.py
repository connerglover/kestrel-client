"""Makes the guidelines PDF, the logo and icon files and the tokens from brand.json, icons.txt and scene.js.

Needs Python with fonttools, pillow and playwright. Run: python branding/source/make.py [folder for page pictures]
"""
import io, json, sys
from pathlib import Path
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont
from PIL import Image
from playwright.sync_api import sync_playwright

here = Path(__file__).parent
root = here.parent
brand = json.loads((here / "brand.json").read_text("utf8"))
colors = {k: v[0] for k, v in brand["colors"].items()}
icons = {}
for block in (here / "icons.txt").read_text("utf8").strip().split("\n\n"):
    head, *rows = block.split("\n")
    key, name = head.split(" ", 1)
    assert all(len(r) <= 16 for r in rows) and len(rows) <= 16, f"{key} is larger than 16 by 16"
    top = (16 - len(rows)) // 2
    icons[key] = {"name": name, "rows": ["." * 16] * top + [r.ljust(16, ".") for r in rows] + ["." * 16] * (16 - top - len(rows))}


def path(rows, x0=0, y0=0, s=1):
    """One rectangle for each run of filled pixels."""
    out = ""
    for y, row in enumerate(rows):
        x = 0
        while x < len(row):
            n = len(row[x:]) - len(row[x:].lstrip("#"))
            if n:
                out += f"M{x0 + x * s} {y0 + y * s}h{n * s}v{s}h-{n * s}z"
            x += n or 1
    return out


def word(text, x, base, size):
    """Letters of Jersey 10 as outlines, so a logo file needs no font."""
    font = TTFont(root / "fonts/Jersey10-Regular.ttf")
    glyphs, table, k, out = font.getGlyphSet(), font.getBestCmap(), size / 75, ""
    for letter in text:
        glyph = glyphs[table[ord(letter)]]
        pen = SVGPathPen(glyphs)
        glyph.draw(pen)
        out += f'<path transform="translate({x} {base}) scale({k} {-k})" d="{pen.getCommands()}"/>'
        x += glyph.width * k
    return out, x


def svg(name, w, h, body, color):
    file = root / name
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" fill="{color}">{body}</svg>\n', "utf8")


def files(marks):
    for n, rows in marks.items():
        im = Image.new("RGBA", (len(rows[0]), len(rows)))
        im.putdata([(255, 255, 255, 255) if c == "#" else (0, 0, 0, 0) for r in rows for c in r])
        im.resize((im.width * 16, im.height * 16), Image.NEAREST).save(root / f"logo/mark-{n}-white.png")
        for tone in ("rust", "cream", "ink"):
            svg(f"logo/mark-{n}-{tone}.svg", len(rows[0]), len(rows), f'<path d="{path(rows)}"/>', colors[tone])
    rows = marks["24"]
    for name, bird, tone in (("on-dark", "rust", "cream"), ("on-light", "rust-deep", "ink"), ("cream", "cream", "cream"), ("ink", "ink", "ink")):
        letters, end = word("Sparrow", 30, 17, 1.5)
        svg(f"logo/sparrow-{name}.svg", round(end), len(rows) + 3, f'<path fill="{colors[bird]}" d="{path(rows)}"/>{letters}', colors[tone])
    svg("logo/app-icon.svg", 32, 32, f'<path fill="{colors["ink"]}" d="M2 0h28v1h1v1h1v28h-1v1h-1v1H2v-1H1v-1H0V2h1V1h1z"/><path d="{path(rows, 4, 8)}"/>', colors["rust"])
    for key, icon in icons.items():
        svg(f"icons/{key}.svg", 16, 16, f'<path d="{path(icon["rows"])}"/>', "currentColor")
    (root / "tokens").mkdir(exist_ok=True)
    (root / "tokens/tokens.json").write_text(json.dumps({**brand, "colors": colors}, indent=2) + "\n", "utf8")
    (root / "tokens/tokens.css").write_text(":root {\n" + "".join(f"  --{k}: {v};\n" for k, v in colors.items()) + f"  --unit: {brand['unit']}px;\n" + "}\n", "utf8")


with sync_playwright() as p:
    folder = Path.home() / "AppData/Local/ms-playwright"
    chrome = max(folder.glob("chromium-*/chrome-win64/chrome.exe"), default=None)
    browser = p.chromium.launch(executable_path=chrome)
    page = browser.new_page(viewport={"width": 1200, "height": 675})
    problems = []
    page.on("pageerror", lambda e: problems.append(str(e)))
    page.add_init_script("window.BRAND = " + json.dumps({**brand, "icons": icons}))
    page.goto((here / "guidelines.html").as_uri())
    page.evaluate("document.fonts.ready")
    page.wait_for_function("window.READY", timeout=60000)
    (root / "logo").mkdir(exist_ok=True)
    files(page.evaluate("MARKS"))
    # What both games show while they load, two pixels for each of the logo's.
    start = browser.new_page()
    start.set_content(f'<style>body{{margin:0}}svg{{display:block;width:232px}}</style>{(root / "logo/sparrow-on-dark.svg").read_text("utf8")}')
    shot = Image.open(io.BytesIO(start.locator("svg").screenshot(omit_background=True))).convert("RGBA")
    shot.crop(shot.getbbox()).save(root.parent / "mod/icon/logo.png", optimize=True)
    over = page.evaluate("""[...document.querySelectorAll('.page')].flatMap((p, i) => { const b = p.getBoundingClientRect();
      return [...p.querySelectorAll('.body *')].filter(e => { const r = e.getBoundingClientRect(); return !e.closest('.free') && r.width && (r.bottom > b.top + 628 || r.right > b.right - 30); })
        .slice(0, 1).map(e => `page ${i + 1}: ${e.className || e.tagName} "${e.textContent.slice(0, 40)}"`); })""")
    if len(sys.argv) > 1:
        out = Path(sys.argv[1])
        out.mkdir(parents=True, exist_ok=True)
        for i, one in enumerate(page.query_selector_all(".page")):
            one.screenshot(path=str(out / f"{i + 1:02}.png"))
    page.pdf(path=str(root / "Sparrow-guidelines.pdf"), width="1200px", height="675px", print_background=True, prefer_css_page_size=True)
    browser.close()
print("\n".join(problems + over) or "Made without problems")
sys.exit(bool(problems + over))
