"""Put the worlds and servers design together as one file, out/places/preview.html.

The pictures come from this computer and stay in ignored out/places/pics.
usage: python -B prototypes/places/build.py
"""
import base64, io, json
from pathlib import Path
from fontTools import subset, ttLib
from PIL import Image

here = Path(__file__).parent
root = here.parents[1]
out = root / "out/places"


def picture(path):
    image = Image.open(path).convert("RGB")
    image.thumbnail((600, 400))
    data = io.BytesIO()
    image.save(data, "webp", quality=74)
    return "data:image/webp;base64," + base64.b64encode(data.getvalue()).decode()


font = ttLib.TTFont(root / "themes/kestrel/Manrope.ttf")
cut = subset.Subsetter(subset.Options(flavor="woff2"))
cut.populate(unicodes=range(32, 127))
cut.subset(font)
data = io.BytesIO()
font.save(data)
page = (here / "index.html").read_text("utf8")
for mark, text in {
    "Manrope.ttf": "data:font/ttf;base64," + base64.b64encode(data.getvalue()).decode(),
    "/*PICS*/": "const PICS = " + json.dumps({p.stem: picture(p) for p in sorted((out / "pics").glob("*.png"))}) + ";",
}.items():
    assert page.count(mark) == 1, mark
    page = page.replace(mark, text)
(out / "preview.html").write_text(page, "utf8")
print(out / "preview.html", round(len(page) / 1024), "KB")
