"""Put the main menu design together as one file, out/home/preview.html.

Minecraft's pictures and the skin come from this computer and stay in ignored out/.
Skins to choose from are the pictures in out/home/skins, named after their players.
usage: python -B prototypes/home/build.py CLIENT_JAR THREE_MIN_JS [SKIN_PNG] [NAME]
"""
import base64, io, json, sys, zipfile
from pathlib import Path
from PIL import Image, ImageChops

here = Path(__file__).parent
root = here.parents[1]
out = root / "out/home"
out.mkdir(parents=True, exist_ok=True)
TILES = """stone dirt grass_top grass_side sand gravel log_spruce log_spruce_top leaves_spruce planks_spruce planks_oak
cobblestone cobblestone_mossy glass glowstone torch_on sandstone_normal sandstone_top sandstone_carved sandstone_smooth
cactus_side cactus_top water_still lava_still coal_ore iron_ore gold_ore diamond_ore snow grass_side_snowed stonebrick
stonebrick_mossy tallgrass fern flower_rose flower_dandelion deadbush redstone_lamp_on log_oak log_oak_top pumpkin_face_on
pumpkin_side pumpkin_top bookshelf ice stonebrick_carved""".split()
GRASS, SPRUCE, WATER = (126, 178, 84), (97, 153, 97), (63, 118, 228)


def tint(image, color):
    return ImageChops.multiply(image, Image.new("RGBA", image.size, color + (255,)))


def png(image):
    data = io.BytesIO()
    image.save(data, "png")
    return "data:image/png;base64," + base64.b64encode(data.getvalue()).decode()


with zipfile.ZipFile(sys.argv[1]) as jar:
    def picture(path):
        image = Image.open(io.BytesIO(jar.read(f"assets/minecraft/textures/{path}.png"))).convert("RGBA")
        return image.crop((0, 0, image.width, image.width))  # First frame of moving ones.

    sheet = Image.new("RGBA", (16, 16 * len(TILES)))
    for at, name in enumerate(TILES):
        tile = picture("blocks/" + name).resize((16, 16), 0)
        if name in ("grass_top", "tallgrass", "fern"):
            tile = tint(tile, GRASS)
        elif name == "leaves_spruce":
            tile = tint(tile, SPRUCE)
        elif name == "water_still":
            tile = tint(tile, WATER)
        elif name == "grass_side":
            tile.alpha_composite(tint(picture("blocks/grass_side_overlay"), GRASS))
        sheet.paste(tile.transpose(Image.FLIP_TOP_BOTTOM), (0, 16 * at))
    skin = Image.open(sys.argv[3]).convert("RGBA") if len(sys.argv) > 3 else picture("entity/steve")
    data = {"tiles": TILES, "sheet": png(sheet), "skins": [["Yours", png(skin)]] + [[p.stem, png(Image.open(p).convert("RGBA"))] for p in sorted((out / "skins").glob("*.png"), key=lambda p: p.stem.lower())]
            + [["Steve", png(picture("entity/steve"))], ["Alex", png(picture("entity/alex"))]],
            "sword": png(picture("items/diamond_sword")), "name": sys.argv[4] if len(sys.argv) > 4 else "Player"}

font = base64.b64encode((root / "themes/kestrel/Manrope.ttf").read_bytes()).decode()
page = (here / "index.html").read_text("utf8")
for mark, text in {
    "/*STYLE*/": (here / "style.css").read_text("utf8").replace("Manrope.ttf", "data:font/ttf;base64," + font),
    "/*DATA*/": "const DATA = " + json.dumps(data) + ";",
    "/*THREE*/": Path(sys.argv[2]).read_text("utf8"),
    **{f"/*{n.upper()}*/": (here / f"{n}.js").read_text("utf8") for n in ("blocks", "scenes", "actors", "sound", "app")},
}.items():
    assert page.count(mark) == 1, mark
    page = page.replace(mark, text)
(out / "preview.html").write_text(page, "utf8")
print(out / "preview.html", round(len(page) / 1024), "KB")
