// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHAPE: usize = 0;
const COLOR: usize = 1;
const SIZE: usize = 2;
const GAP: usize = 3;
const WIDTH: usize = 4;
const DOT: usize = 5;
const OUTLINE: usize = 6;
const STRENGTH: usize = 7;
const BLEND: usize = 8;
const THIRD: usize = 9;
const PLAYER: usize = 10;
const TINT: usize = 11;
const MOVING: usize = 12;
const HIT: usize = 13;
struct Seen {
    hits: i32,
    when: i32,
    begun: bool,
    /// How far it is spread now.
    wide: f32,
    now: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "crosshair", "name": "Crosshair", "note": "Your own crosshair, and how it reacts. Reactions are off on servers known to forbid them.", "group": "Game HUD", "reads": ["keys", "fight", "aim"], "changes": ["crosshair", "crosshair_color", "crosshair_size", "crosshair_gap", "crosshair_width", "crosshair_dot", "crosshair_outline", "crosshair_strength", "crosshair_blend", "crosshair_third", "crosshair_tint", "crosshair_grow", "crosshair_spread", "crosshair_mark"], "settings": [
    {"id": "shape", "label": "Shape", "kind": "choice", "default": "Cross", "choices": ["Minecraft", "Cross", "Dot", "Circle", "Square", "Arrow", "None"]},
    {"id": "color", "label": "Color", "kind": "color", "default": "#ffffff"},
    {"id": "size", "label": "Size", "kind": "slider", "default": 5.0, "min": 1, "max": 20, "step": 1},
    {"id": "gap", "label": "Gap", "kind": "slider", "default": 2.0, "min": 0, "max": 12, "step": 1},
    {"id": "width", "label": "Thickness", "kind": "slider", "default": 1.0, "min": 1, "max": 6, "step": 1},
    {"id": "dot", "label": "Dot in the middle", "kind": "toggle", "default": false},
    {"id": "outline", "label": "Dark outline", "kind": "slider", "default": 0.0, "min": 0, "max": 3, "step": 0.5},
    {"id": "strength", "label": "Visibility", "kind": "slider", "default": 100.0, "min": 10, "max": 100, "step": 5, "unit": "%"},
    {"id": "blend", "label": "Invert what is behind it", "note": "As Minecraft's own does. It stays visible on any background.", "kind": "toggle", "default": false},
    {"id": "third", "label": "Show in third person", "kind": "toggle", "default": false},
    {"id": "player", "under": "Reactions", "label": "On a player in reach", "kind": "choice", "default": "Stay", "choices": ["Stay", "Color", "Grow", "Both"]},
    {"id": "tint", "label": "Color on a player", "kind": "color", "default": "#ff4d4d"},
    {"id": "moving", "label": "While moving", "kind": "choice", "default": "Stay", "choices": ["Stay", "Spread"]},
    {"id": "hit", "label": "Short mark after a hit", "kind": "toggle", "default": false}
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
            ("crosshair_third", THIRD),
        ] {
            out.set(change, g.num(at));
        }
        out.set("crosshair_strength", g.num(STRENGTH) / 100.);

        let now = g.always.now;
        let past = (now - s.now).clamp(0, 100) as f32;
        s.now = now;
        if g.aim.off != 0 {
            return;
        }
        let way = g.choice(PLAYER);
        if g.aim.player != 0 && way & 1 != 0 {
            out.set("crosshair_tint", g.num(TINT));
        }
        if g.aim.player != 0 && way & 2 != 0 {
            out.set("crosshair_grow", 1.35);
        }
        let k = &g.keys;
        let moves = k.forward | k.left | k.back | k.right | k.jump != 0;
        let to = if moves && g.choice(MOVING) == 1 {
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
