// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHAPE: usize = 0;
// Kestrel itself reads the drawing, which is setting 1.
const COLOR: usize = 2;
const SIZE: usize = 3;
const GAP: usize = 4;
const WIDTH: usize = 5;
const DOT: usize = 6;
const OUTLINE: usize = 7;
const STRENGTH: usize = 8;
const BLEND: usize = 9;
const CONTRAST: usize = 10;
const THIRD: usize = 11;
const PLAYER: usize = 12;
const TINT: usize = 13;
const CREATURE: usize = 14;
const CREATURE_TINT: usize = 15;
const MOVING: usize = 16;
const BOW: usize = 17;
const HIT: usize = 18;
const HEALTH: usize = 19;
struct Seen {
    hits: i32,
    when: i32,
    begun: bool,
    /// How far it is spread now.
    wide: f32,
    now: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "crosshair", "name": "Crosshair", "note": "Your own crosshair, and how it reacts. Reactions are off on servers known to forbid them.", "words": "cross hair reticle aim cursor custom", "group": "Game HUD", "reads": ["keys", "player", "fight", "aim"], "changes": ["crosshair", "crosshair_color", "crosshair_size", "crosshair_gap", "crosshair_width", "crosshair_dot", "crosshair_outline", "crosshair_strength", "crosshair_blend", "crosshair_contrast", "crosshair_third", "crosshair_tint", "crosshair_grow", "crosshair_spread", "crosshair_mark"], "settings": [
    {"id": "shape", "label": "Shape", "kind": "choice", "default": "Cross", "choices": ["Minecraft", "Cross", "Dot", "Circle", "Square", "Arrow", "None", "Drawn"]},
    {"id": "drawing", "label": "Your drawing", "note": "Size makes it larger, and thickness its lines.", "kind": "drawing", "default": "vlf5fblfjfpl5fbfljfpf", "choices": ["vlf5fblfjfpl5fbfljfpf", "vlf7fnl7fnf", "vlfbfjlbfjf", "vlffff", "voffa", "voffalffff", "vl5fbfljfpflfjfp", "vl77bbljbn7l7nbjljjnn", "vl7nfflffnn", "vl55p5l5pppl555plp5pp", "vl5595l5559l5p9pl5l5pll5p5lp5p9llppplplpp", "vlf5pflfppfl5ffpl5ff5", "vlf5fblfjfpl5fbfljfpflffff", "vaa12aa52aa92aad2lffff", "va9e4a964lffff", "voff7lf2f8lfmfsl2f8flmfsf", "vaa16lfffflf5f9", "voff4", "vl8kfdlfdmkl8qfjlfjmq", "vlf6ffl7kfflffnk"]},
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "size", "label": "Size", "kind": "slider", "default": 5.0, "min": 1, "max": 20, "step": 1},
    {"id": "gap", "label": "Gap", "kind": "slider", "default": 2.0, "min": 0, "max": 12, "step": 1, "needs": ["shape", "Cross"]},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 1.0, "min": 1, "max": 6, "step": 1, "needs": ["shape", "Cross", "Circle", "Square", "Arrow", "Drawn"]},
    {"id": "dot", "label": "Dot in the middle", "kind": "toggle", "default": false, "needs": ["shape", "Cross", "Circle", "Square", "Arrow"]},
    {"id": "outline", "label": "Dark outline", "kind": "slider", "default": 0.0, "min": 0, "max": 3, "step": 0.5},
    {"id": "strength", "label": "Visibility", "kind": "slider", "default": 100.0, "min": 10, "max": 100, "step": 5, "unit": "%"},
    {"id": "blend", "label": "Invert what is behind it", "note": "As Minecraft's own does. On gray, such as stone, it turns gray too.", "kind": "toggle", "default": false},
    {"id": "contrast", "label": "Black or white", "note": "White on anything dark and black on anything bright, at every spot. The outline is the opposite. It replaces color and inverting.", "kind": "toggle", "default": false},
    {"id": "third", "label": "Show in third person", "kind": "toggle", "default": true},
    {"id": "player", "under": "Reactions", "label": "On a player in reach", "kind": "choice", "default": "Stay", "choices": ["Stay", "Color", "Grow", "Both"]},
    {"id": "tint", "label": "Color on a player", "kind": "color", "default": "#ff4d4d", "needs": ["player", "Color", "Both"]},
    {"id": "creature", "label": "On a creature in reach", "kind": "choice", "default": "Stay", "choices": ["Stay", "Color", "Grow", "Both"]},
    {"id": "creature_tint", "label": "Color on a creature", "kind": "color", "default": "#ffc46b", "needs": ["creature", "Color", "Both"]},
    {"id": "moving", "label": "While moving", "kind": "choice", "default": "Stay", "choices": ["Stay", "Spread"]},
    {"id": "bow", "label": "Close in while drawing a bow", "note": "It is together once the shot is as strong as it gets.", "kind": "toggle", "default": false},
    {"id": "hit", "label": "Short mark after a hit", "kind": "toggle", "default": false},
    {"id": "health", "label": "Color by your own health", "note": "From green over yellow to red. A color for a player or creature comes first.", "kind": "toggle", "default": false}
]}"##,
    Seen = Seen {
        hits: 0,
        when: -10000,
        begun: false,
        wide: 0.,
        now: 0
    },
    |s, g, out| {
        for (change, at) in [
            ("crosshair", SHAPE),
            ("crosshair_color", COLOR),
            ("crosshair_size", SIZE),
            ("crosshair_gap", GAP),
            ("crosshair_width", WIDTH),
            ("crosshair_dot", DOT),
            ("crosshair_outline", OUTLINE),
            ("crosshair_blend", BLEND),
            ("crosshair_contrast", CONTRAST),
            ("crosshair_third", THIRD),
        ] {
            out.set(change, g.num(at));
        }
        out.set("crosshair_strength", g.num(STRENGTH) / 100.);

        if g.on(HEALTH) && g.player.health_most > 0. {
            let part = (g.player.health / g.player.health_most).clamp(0., 1.);
            let red = (255. * (2. - 2. * part).min(1.)) as i32;
            let green = (255. * (2. * part).min(1.)) as i32;
            out.set("crosshair_tint", (red << 16 | green << 8 | 64) as f32);
        }
        let now = g.always.now;
        let past = (now - s.now).clamp(0, 100) as f32;
        s.now = now;
        if g.aim.off != 0 {
            return;
        }
        let (way, tint) = if g.aim.player != 0 {
            (g.choice(PLAYER), TINT)
        } else if g.act.creature != 0 {
            (g.choice(CREATURE), CREATURE_TINT)
        } else {
            (0, TINT)
        };
        if way & 1 != 0 {
            out.set("crosshair_tint", g.num(tint));
        }
        if way & 2 != 0 {
            out.set("crosshair_grow", 1.35);
        }
        let k = &g.keys;
        let moves = k.forward | k.left | k.back | k.right | k.jump != 0;
        let to = if g.on(BOW) && g.act.bow > 0. {
            (1. - g.act.bow) * 7.
        } else if moves && g.choice(MOVING) == 1 {
            4.
        } else {
            0.
        };
        let step = past * 0.03;
        s.wide += (to - s.wide).clamp(-step, step);
        if s.wide > 0.01 {
            out.set("crosshair_spread", s.wide);
        }
        if g.fight.hits != s.hits && s.begun {
            s.when = now;
        }
        (s.hits, s.begun) = (g.fight.hits, true);
        let left = 1. - (now - s.when) as f32 / 250.;
        if g.on(HIT) && left > 0. {
            out.set("crosshair_mark", left);
        }
    }
);
