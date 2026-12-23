// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const PLAYER: usize = 0;
const COLOR: usize = 1;
const MOVING: usize = 2;
const HIT: usize = 3;
struct Seen {
    hits: i32,
    when: i32,
    begun: bool,
    /// How far it is spread now.
    wide: f32,
    now: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "reactive_crosshair", "name": "Reactive crosshair", "note": "Changes with what you aim at. Off on servers known to forbid it.", "group": "Looks", "reads": ["keys", "fight", "aim"], "changes": ["crosshair_tint", "crosshair_grow", "crosshair_spread", "crosshair_mark"], "settings": [
    {"id": "player", "label": "On a player in reach", "kind": "choice", "default": "Both", "choices": ["Color", "Grow", "Both"]},
    {"id": "color", "label": "Color", "kind": "color", "default": "#ff4d4d"},
    {"id": "moving", "label": "While moving", "kind": "choice", "default": "Stay", "choices": ["Stay", "Spread"]},
    {"id": "hit", "label": "After a hit", "note": "Shows a short mark", "kind": "toggle", "default": true}
]}"##,
    Seen = Seen {
        hits: 0,
        when: -10000,
        begun: false,
        wide: 0.,
        now: 0
    },
    |s, g, out| {
        let now = g.always.now;
        let past = (now - s.now).clamp(0, 100) as f32;
        s.now = now;
        if g.aim.off != 0 {
            return;
        }
        if g.aim.player != 0 {
            if g.choice(PLAYER) != 1 {
                out.set("crosshair_tint", g.num(COLOR));
            }
            if g.choice(PLAYER) != 0 {
                out.set("crosshair_grow", 1.35);
            }
        }
        let k = &g.keys;
        let moves = k.forward | k.left | k.back | k.right | k.jump != 0;
        let to = if moves && g.choice(MOVING) == 1 { 4. } else { 0. };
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
