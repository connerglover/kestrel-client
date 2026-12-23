"""Put the preview of stages 1 to 8 into one file, out/stages/preview.html.

usage: python -B prototypes/stages/build.py
Needs Pillow and fonttools.
"""
import base64, io, sys
from pathlib import Path
from PIL import Image
from fontTools import subset
from fontTools.ttLib import TTFont

here = Path(__file__).parent
root = here.parents[1]
data = lambda kind, raw: f"data:{kind};base64,{base64.b64encode(raw).decode()}"

font = TTFont(root / "themes/kestrel/Manrope.ttf")
cut = subset.Subsetter()
cut.populate(unicodes=[*range(32, 127), 0xB0, 0x2026, 0x2019])
cut.subset(font)
font.flavor = "woff"
small = io.BytesIO()
font.save(small)

picture = io.BytesIO()
Image.open(root / "themes/kestrel/valley.jpg").convert("RGB").resize((1200, 675)).save(picture, "JPEG", quality=68)

style = (here / "style.css").read_text("utf8")
style = style.replace("FONT", data("font/woff", small.getvalue())).replace("VALLEY", data("image/jpeg", picture.getvalue()))
names = [root / "prototypes/menus/parts.js", here / "app.js", here / "later.js"]
script = "(() => {\n" + "\n".join(n.read_text("utf8") for n in names) + "\n})();"
page = (here / "index.html").read_text("utf8").replace("/*STYLE*/", style).replace("/*SCRIPT*/", script)
out = root / "out/stages"
out.mkdir(parents=True, exist_ok=True)
(out / "preview.html").write_text(page, "utf8")
print(len(page) >> 10, "KB")
