"""Draws the icons of the launcher, apps/launcher/kestrel.ico, and of the game's
window, mod/icon, and those of the packages, tools/msix and tools/dmg, from the approved app icon in branding/logo. Run it from the
repository root after changing the bird."""
import io, json, re, struct
from PIL import Image, ImageDraw

colors = json.load(open("branding/source/brand.json", encoding="utf-8"))["colors"]
TILE, BIRD = colors["ink"][0], colors["rust"][0]
# Icon size: which cut of the bird, and how often each of its pixels repeats.
SIZES = {16: (11, 1), 20: (16, 1), 24: (16, 1), 32: (24, 1), 40: (16, 2), 48: (16, 2),
         64: (24, 2), 128: (24, 4), 256: (24, 8)}
# Only for packages.
MORE = {44: (16, 2), 50: (16, 2), 88: (24, 3), 100: (24, 3), 150: (24, 4), 300: (24, 8), 512: (24, 16), 1024: (24, 32)}


def draw(size):
    cut, step = (SIZES | MORE)[size]
    out = Image.new("RGBA", (size, size))
    pen = ImageDraw.Draw(out)
    unit, last = max(1, size // 32), size - 1
    # The corners step like the ones of every other box.
    for inset, down in ((2, 0), (1, 1), (0, 2)) if size >= 32 else ((1, 0), (0, 1)):
        x, y = inset * unit, down * unit
        pen.rectangle((x, y, last - x, last - y), TILE)
    svg = open(f"branding/logo/mark-{cut}-rust.svg", encoding="utf-8").read()
    wide, high = map(int, re.search(r'viewBox="0 0 (\d+) (\d+)"', svg).groups())
    left, top = (size - wide * step) // 2, (size - high * step + step) // 2
    for x, y, w in re.findall(r"M(\d+) (\d+)h(\d+)v1", svg):
        x, y, w = int(x) * step + left, int(y) * step + top, int(w) * step
        pen.rectangle((x, y, x + w - 1, y + step - 1), BIRD)
    return out


pictures = []
for size in SIZES:
    data = io.BytesIO()
    draw(size).save(data, "PNG")
    pictures.append((size, data.getvalue()))
for size, data in pictures:
    if size in (16, 32):
        with open(f"mod/icon/{size}.png", "wb") as f:
            f.write(data)
at = 6 + 16 * len(pictures)
with open("apps/launcher/kestrel.ico", "wb") as f:
    f.write(struct.pack("<3H", 0, 1, len(pictures)))
    for size, data in pictures:
        f.write(struct.pack("<4B2H2I", size % 256, size % 256, 0, 0, 1, 32, len(data), at))
        at += len(data)
    for _, data in pictures:
        f.write(data)
# Windows picks by the end of the name: how large the screen draws, or the exact size.
for name, size in (("Square44x44Logo.scale-100", 44), ("Square44x44Logo.scale-200", 88), ("Square150x150Logo.scale-100", 150),
                   ("Square150x150Logo.scale-200", 300), ("StoreLogo.scale-100", 50), ("StoreLogo.scale-200", 100)):
    draw(size).save(f"tools/msix/{name}.png")
for size in (16, 24, 32, 48, 256):
    for end in ("", "_altform-unplated"):
        draw(size).save(f"tools/msix/Square44x44Logo.targetsize-{size}{end}.png")
draw(1024).save("tools/dmg/kestrel.icns", append_images=[draw(size) for size in (16, 32, 64, 128, 256, 512)])
