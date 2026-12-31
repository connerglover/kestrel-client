"""Draw what players can wear and do in Online Play. All of it is Sparrow's own.

python tools/online-looks.py  writes crates/online/looks/all.json, with capes as pictures in the
game's usual layout, and hats, wings and emotes in the format of Horizon's docs/cosmetics.md.
"""
import base64, io, json, math
from pathlib import Path
from PIL import Image

rgb = lambda h: tuple(int(h[i:i + 2], 16) for i in (1, 3, 5)) + (255,)
shade = lambda c, k: tuple(min(255, round(n * k)) for n in c[:3]) + (c[3],)


def png(im):
    out = io.BytesIO()
    im.save(out, "PNG", optimize=True)
    return base64.b64encode(out.getvalue()).decode()


BIRD = ["a........a", "aa......aa", "aaa.aa.aaa", ".aaaaaaaa.", "..aaaaaa..", "....aa....", "...a..a..."]
STARS = [(1, 2), (6, 4), (3, 7), (8, 10), (2, 12), (5, 1), (7, 13)]
CAPES = {
    "kestrel": ("#bd5f31", "#f2e6cf", "bird"), "night": ("#1b2a44", "#ffc46b", "night"),
    "lantern": ("#8f4422", "#ffc46b", "stripe"), "moss": ("#4d6b35", "#8fb866", "check"),
    "harbor": ("#6d8798", "#f2e6cf", "stripe"), "chess": ("#23262c", "#f2e6cf", "check"),
    "snow": ("#dfe6ec", "#6d8798", "bird"), "ember": ("#e2705f", "#ffc46b", "night"),
}


def cape(a, b, kind):
    a, b = rgb(a), rgb(b)
    face = Image.new("RGBA", (10, 16), a)
    for y in range(16):
        for x in range(10):
            on = {"bird": 4 <= y < 11 and BIRD[y - 4][x] == "a", "stripe": x in (4, 5),
                  "check": (x // 2 + y // 2) % 2 == 1, "night": (x, y) in STARS}[kind]
            c = b if on or y > 13 else a
            # Folds, so that it looks like cloth.
            face.putpixel((x, y), shade(c, 1.06 if x % 4 == 1 else 0.94 if x % 4 == 3 else 1))
    im = Image.new("RGBA", (64, 32))
    im.paste(face, (1, 1))
    im.paste(face.transpose(Image.FLIP_LEFT_RIGHT), (12, 1))
    for x, y, w, h in ((1, 0, 10, 1), (0, 1, 1, 16), (11, 1, 1, 16)):
        im.paste(shade(a, 0.85), (x, y, x + w, y + h))
    im.paste(shade(b, 0.85), (11, 0, 21, 1))
    return png(im)


class Model:
    """Boxes in the game's own way of folding a picture around them."""

    def __init__(self, size=64):
        self.im, self.x, self.y, self.row = Image.new("RGBA", (size, size)), 0, 0, 0

    def box(self, origin, size, paint, **more):
        w, h, d = size
        if self.x + 2 * (w + d) > self.im.width:
            self.x, self.y, self.row = 0, self.y + self.row, 0
        x, y = self.x, self.y
        assert y + d + h <= self.im.height, "the picture is full"
        self.x, self.row = x + 2 * (w + d), max(self.row, d + h)
        sides = {"top": (x + d, y, w, d), "under": (x + d + w, y, w, d), "right": (x, y + d, d, h),
                 "front": (x + d, y + d, w, h), "left": (x + d + w, y + d, d, h), "back": (x + 2 * d + w, y + d, w, h)}
        for side, (l, t, wide, high) in sides.items():
            for j in range(high):
                for i in range(wide):
                    self.im.putpixel((l + i, t + j), paint(side, i, j, wide, high))
        return {"origin": origin, "size": size, "uv": [x, y], **more}


def grain(c, i, j):
    return shade(c, 1.05 if (i * 7 + j * 5) % 6 == 0 else 0.95 if (i * 3 + j * 11) % 7 == 0 else 1)


plain = lambda c: lambda side, i, j, w, h: grain(rgb(c), i, j)


def item(id, slot, bone, model, parts, animations=()):
    return {"format": 1, "id": id, "slot": slot, "bone": bone, "texture": {"png": png(model.im)}, "parts": parts, "animations": list(animations)}


def hat(name):
    m = Model()
    # Over the second layer of a skin's head, which stands half a pixel out.
    if name == "top":
        band = lambda side, i, j, w, h: rgb("#bd5f31") if side not in ("top", "under") and j == h - 1 else grain(rgb("#2b2f37"), i, j)
        cubes = [m.box([-5, -8.9, -5], [10, 1, 10], plain("#23262c")), m.box([-3, -14.9, -3], [6, 6, 6], band)]
    elif name == "crown":
        def paint(side, i, j, w, h):
            if side in ("top", "under") or j == 0 and i % 3 != 0:
                return (0, 0, 0, 0)
            if j == 2 and i in (3, 4):
                return rgb("#e2705f")
            return shade(rgb("#ffc46b"), 0.82 if j == h - 1 else 1.08 if j == 0 else 1)
        cubes = [m.box([-4, -11, -4], [8, 4, 8], paint, inflate=0.7)]
    elif name == "straw":
        weave = lambda c: lambda side, i, j, w, h: shade(rgb(c), 1.06 if (i + j) % 2 else 0.95)
        band = lambda side, i, j, w, h: rgb("#8f4422") if side not in ("top", "under") and j == h - 1 else weave("#d9b668")(side, i, j, w, h)
        cubes = [m.box([-7, -8.9, -7], [14, 1, 14], weave("#d9b668")), m.box([-4, -11.9, -4], [8, 3, 8], band)]
    else:
        iron = plain("#4a4f57")
        def glass(side, i, j, w, h):
            return shade(rgb("#ffc46b"), 0.75) if i in (0, w - 1) else rgb("#ffe2ad") if 1 < j < 4 else rgb("#ffc46b")
        cubes = [m.box([-2, -8.8, -2], [4, 1, 4], iron), m.box([-2, -13.8, -2], [4, 5, 4], glass), m.box([-3, -14.8, -3], [6, 1, 6], iron), m.box([-1, -15.8, -1], [2, 1, 2], iron)]
    return item(f"hat_{name}", "head", "head", m, [{"name": "hat", "cubes": cubes}])


WINGS = {"kestrel": ("#bd5f31", "#23262c"), "raven": ("#23262c", "#4a4f57"), "dove": ("#f2f2f2", "#a9b8c5"), "moth": ("#d9c27a", "#8f4422")}


def wings(name, a, b):
    m, a, b = Model(), rgb(a), rgb(b)
    parts = []
    for side in (-1, 1):
        cubes = []
        for n in range(7):
            i = n * 2
            top = round(5 * math.sin(i / 12 * 2.2))
            long = max(3, round(15 - i * 0.75))

            def paint(face, x, y, w, h, n=n, long=long):
                if face in ("top", "under"):
                    return shade(b if face == "under" else a, 0.9)
                tip = y > h - 5 or n % 2 == 1 and x == w - 1 and y > 2
                return shade(b if tip else a, 1.05 if (y + n) % 4 == 0 else 0.94 if (y + n) % 4 == 2 else 1)

            # Outer feathers lie a little further back.
            cubes.append(m.box([side * (1 + i) - (2 if side < 0 else 0), -top, n * 0.35], [2, long, 1], paint))
        parts.append({"name": "left" if side > 0 else "right", "pivot": [0, 2, 2.4], "rotation": [0, side * -14, 0], "cubes": cubes})
    flap = [{"part": p, "motion": "swing", "axis": "y", "amplitude": 9, "period": 56, "phase": f} for p, f in (("left", 0), ("right", 0.5))]
    return item(f"wings_{name}", "back", "body", m, parts, flap)


def emote(id, length, tracks, loop=False, blend=5):
    of = lambda keys: [{"t": t, **{k: v for k, v in zip(("rotation", "offset"), at) if v}} for t, *at in keys]
    return {"format": 1, "id": f"emote_{id}", "slot": "emote", "parts": [],
            "emote": {"length": length, "loop": loop, "blend": blend, "tracks": [{"part": p, "keys": of(k)} for p, k in tracks.items()]}}


def again(a, b, start, step, times):
    """From one pose to the other and back."""
    return [(start + step * n, *(b if n % 2 else a)) for n in range(times)]


EMOTES = [
    emote("wave", 56, {"right_arm": [(0,)] + again(([0, 0, 165],), ([0, 0, 125],), 8, 7, 6) + [(56,)], "head": [(0,), (10, [0, 0, 6]), (46, [0, 0, 6]), (56,)]}),
    emote("bow", 48, {
        "body": [(0,), (14, [32, 0, 0], [0, 1.5, -5]), (32, [32, 0, 0], [0, 1.5, -5]), (48,)],
        "head": [(0,), (14, [38, 0, 0], [0, 1.5, -5]), (32, [38, 0, 0], [0, 1.5, -5]), (48,)],
        "right_arm": [(0,), (14, [-35, 0, -45], [0, 1.5, -4]), (32, [-35, 0, -45], [0, 1.5, -4]), (48,)],
        "left_arm": [(0,), (14, [35, 0, -8], [0, 1.5, -4]), (32, [35, 0, -8], [0, 1.5, -4]), (48,)]}),
    emote("clap", 60, {
        "right_arm": [(0,)] + again(([-80, -12, 0],), ([-80, -38, 0],), 8, 4, 12) + [(60,)],
        "left_arm": [(0,)] + again(([-80, 12, 0],), ([-80, 38, 0],), 8, 4, 12) + [(60,)]}),
    emote("point", 56, {"right_arm": [(0,), (8, [-95, 0, 0]), (46, [-90, 0, 0]), (56,)], "left_arm": [(0,), (8, [10, 0, -8]), (46, [10, 0, -8]), (56,)]}),
    emote("sit", 200, {
        "root": [(0, None, [0, 10, 0])],
        "right_leg": [(0, [-86, 14, 0])], "left_leg": [(0, [-86, -14, 0])],
        "right_arm": [(0, [-34, 0, 0]), (100, [-30, 0, 0])], "left_arm": [(0, [-34, 0, 0]), (100, [-30, 0, 0])]}, blend=8),
    emote("dance", 160, {
        "root": again((None, [2, 0, 0]), (None, [-2, -1.5, 0]), 0, 10, 16),
        "body": again(([0, 12, 0],), ([0, -12, 0],), 0, 10, 16),
        "right_arm": again(([-150, 0, 12],), ([-40, 0, 20],), 0, 10, 16),
        "left_arm": again(([-40, 0, -20],), ([-150, 0, -12],), 0, 10, 16),
        "right_leg": again(([-22, 0, 4],), ([0, 0, 0],), 0, 10, 16),
        "left_leg": again(([0, 0, 0],), ([-22, 0, -4],), 0, 10, 16)}),
]

all = {
    "capes": {name: cape(*how) for name, how in CAPES.items()},
    "items": [hat(n) for n in ("top", "crown", "straw", "lantern")] + [wings(n, *c) for n, c in WINGS.items()] + EMOTES,
}
to = Path(__file__).parent.parent / "crates/online/looks/all.json"
to.write_text(json.dumps(all, indent=1) + "\n", encoding="utf8", newline="\n")
print(to.stat().st_size // 1024, "KB")
