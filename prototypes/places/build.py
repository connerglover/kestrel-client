"""Put a design together as one file, out/FOLDER/preview.html.

The pictures come from this computer and stay in ignored out/places/pics.
usage: python -B prototypes/places/build.py [places or pause]
"""
import base64, io, json, sys
from pathlib import Path
from fontTools import subset, ttLib
from PIL import Image

root = Path(__file__).parents[2]
name = sys.argv[1] if len(sys.argv) > 1 else "places"
here = root / "prototypes" / name
out = root / "out" / name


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
    "/*PICS*/": "const PICS = " + json.dumps({p.stem: picture(p) for p in sorted((root / "out/places/pics").glob("*.png")) if p.stem in page}) + ";",
}.items():
    assert page.count(mark) == 1, mark
    page = page.replace(mark, text)
(out / "preview.html").write_text(page, "utf8")
print(out / "preview.html", round(len(page) / 1024), "KB")
