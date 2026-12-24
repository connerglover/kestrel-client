"""Draws the icons of the launcher, apps/launcher/kestrel.ico, and of the game's
window, mod/icon, from the mark in the default theme. Run it from the repository
root after changing the mark."""
import io, re, struct
from PIL import Image, ImageDraw

TILE, BIRD = "#f2f2f2", "#181818"
theme = open("themes/kestrel/theme.kui", encoding="utf-8").read()
mark = re.search(r'let i_mark = "([^"]+)"', theme)[1]
points = []
for kind, numbers in re.findall(r"([MLC])([^MLCZ]+)", mark):
    n = [float(x) for x in numbers.split()]
    step = list(zip(n[::2], n[1::2]))
    if kind == "C":
        a, b, c, d = points[-1], *step
        step = [
            tuple((1 - t) ** 3 * p + 3 * (1 - t) ** 2 * t * q + 3 * (1 - t) * t * t * r + t**3 * s
                  for p, q, r, s in zip(a, b, c, d))
            for t in (i / 32 for i in range(1, 33))
        ]
    points += step


def draw(size):
    big = size * 8
    out = Image.new("RGBA", (big, big))
    pen = ImageDraw.Draw(out)
    # Small icons need every pixel, so their bird is larger.
    edge, width = (0, 0.86) if size <= 24 else (big * 0.04, 0.70)
    pen.rounded_rectangle((edge, edge, big - 1 - edge, big - 1 - edge), big * 0.22, TILE)
    scale = big * width / 24
    left, top = big / 2 - 13 * scale, big / 2 - 14.2 * scale
    pen.polygon([(left + x * scale, top + y * scale) for x, y in points], BIRD)
    return out.resize((size, size), Image.Resampling.BOX)


pictures = []
for size in (16, 20, 24, 32, 40, 48, 64, 128, 256):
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
