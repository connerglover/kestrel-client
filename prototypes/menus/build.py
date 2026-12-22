"""Put the menu design together in out/design. Open out/design/index.html.

Pictures of the game come from this computer and stay in ignored out/.
usage: python -B prototypes/menus/build.py CLIENT_JAR
"""
import io, json, shutil, sys, zipfile
from pathlib import Path
from PIL import Image

here = Path(__file__).parent
root = here.parents[1]
out = root / "out/design"
(out / "tex").mkdir(parents=True, exist_ok=True)
for name in ("index.html", "style.css", "data.js", "parts.js", "app.js"):
    shutil.copy(here / name, out / name)
shutil.copy(root / "themes/kestrel/Manrope.ttf", out)
pack = json.loads((root / "shaders/kestrel/pack.json").read_text("utf8"))

BLOCKS = """stone cobblestone dirt planks_oak planks_spruce planks_birch sand gravel log_oak:log_oak_top
log_spruce:log_spruce_top stonebrick brick obsidian glass wool_colored_white wool_colored_red wool_colored_blue
diamond_ore iron_ore gold_ore coal_ore diamond_block iron_block gold_block bookshelf:planks_oak glowstone sandstone_normal:sandstone_top
tnt_side:tnt_top redstone_block quartz_block_side:quartz_block_top crafting_table_front:crafting_table_top furnace_front_off:furnace_top
dispenser_front_horizontal:furnace_top noteblock jukebox_side:jukebox_top piston_side:piston_top_normal hay_block_side:hay_block_top
pumpkin_side:pumpkin_top melon_side:melon_top netherrack soul_sand end_stone sponge clay ice emerald_block
lapis_block coal_block enchanting_table_side:enchanting_table_top""".split()
FLAT = "torch_on redstone_torch_on lever ladder rail_normal rail_golden flower_rose sapling_oak web vine".split()
items, blocks = [], []
with zipfile.ZipFile(sys.argv[1]) as jar:
    def picture(path):
        image = Image.open(io.BytesIO(jar.read(f"assets/minecraft/textures/{path}.png"))).convert("RGBA")
        return image.crop((0, 0, image.width, image.width))  # First frame of moving ones.

    def shade(image, k):
        r, g, b, a = image.split()
        return Image.merge("RGBA", [c.point(lambda v: int(v * k)) for c in (r, g, b)] + [a])

    for name in jar.namelist():
        if name.startswith("assets/minecraft/textures/items/") and name.endswith(".png"):
            item = Path(name).stem
            if any(w in item for w in ("overlay", "empty_armor", "quiver", "ruby", "pulling", "_base", "barrier")):
                continue
            picture("items/" + item).save(out / f"tex/{item}.png")
            items.append(item)
    for entry in BLOCKS:
        side, _, top = entry.partition(":")
        s = picture("blocks/" + side).resize((32, 32), 0)
        t = picture("blocks/" + (top or side)).resize((32, 32), 0)
        cube = Image.new("RGBA", (64, 64))
        # Each face is a slanted copy of its square. Coefficients go from cube to texture.
        for face, light, m in (
            (t, 1, (0.5714, 1.1428, -22.86, -0.5714, 1.1428, 13.71)),
            (s, 0.8, (1.1428, 0, -4.57, -0.5333, 1.0667, -17.07)),
            (s, 0.6, (1.1428, 0, -36.57, 0.5333, 1.0667, -51.2)),
        ):
            layer = shade(face, light).transform((64, 64), Image.AFFINE, m, 0)
            cube.alpha_composite(layer)
        cube.save(out / f"tex/{side}.png")
        blocks.append(side)
    for name in FLAT:
        picture("blocks/" + name).save(out / f"tex/{name}.png")
        items.append(name)
    for slot in ("helmet", "chestplate", "leggings", "boots"):
        picture(f"items/empty_armor_slot_{slot}").save(out / f"tex/empty_{slot}.png")
    icons = Image.open(io.BytesIO(jar.read("assets/minecraft/textures/gui/icons.png"))).convert("RGBA")
    for name, x, y in (("heart", 52, 0), ("heart_half", 61, 0), ("heart_none", 16, 0), ("food", 52, 27),
                       ("food_half", 61, 27), ("food_none", 16, 27), ("armor", 34, 9), ("armor_none", 16, 9), ("air", 16, 18)):
        icons.crop((x, y, x + 9, y + 9)).save(out / f"tex/hud_{name}.png")
    skin = Image.open(io.BytesIO(jar.read("assets/minecraft/textures/entity/steve.png"))).convert("RGBA")
    skin.save(out / "tex/skin.png")
    for kind in ("iron", "diamond"):
        for n in (1, 2):
            sheet = jar.read(f"assets/minecraft/textures/models/armor/{kind}_layer_{n}.png")
            Image.open(io.BytesIO(sheet)).convert("RGBA").save(out / f"tex/armor_{kind}_{n}.png")
    skin.crop((8, 8, 16, 16)).save(out / "tex/head.png")
(out / "local.js").write_text(
    f"const PACK = {json.dumps(pack)};\nconst ITEMS = {json.dumps(items)};\nconst BLOCKS = {json.dumps(blocks)};\n", "utf8")
print(len(items), "items,", len(blocks), "blocks")
