// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, Fixed};

const GLIDING: usize = 0;
const SPEED: usize = 1;
const ROCKETS: usize = 2;
const WARN: usize = 3;

struct Was {
    at: [f64; 3],
    now: i32,
    /// Blocks a second, evened out.
    speed: f64,
}
/// The standard library's needs more than a plugin has.
fn root(n: f64) -> f64 {
    if n <= 0. {
        return 0.;
    }
    let mut x = if n > 1. { n } else { 1. };
    for _ in 0..24 {
        x = (x + n / x) / 2.;
    }
    x
}

kestrel_sdk::plugin!(
    r##"{"id": "elytra", "name": "Elytra", "note": "How worn your elytra is, how fast you glide and how many rockets are left.", "words": "wings flight speed firework rockets durability 1.9", "versions": ["26.4.1"], "group": "HUD", "unit": "%", "reads": ["duel", "items", "player"], "settings": [
    {"id": "gliding", "label": "Only while gliding", "kind": "toggle", "default": false},
    {"id": "speed", "label": "Speed", "kind": "toggle", "default": true},
    {"id": "rockets", "label": "Rockets", "kind": "toggle", "default": true},
    {"id": "warn", "label": "Warn below", "kind": "slider", "default": 10.0, "min": 0, "max": 50, "step": 5, "unit": "%"}
]}"##,
    Was = Was {
        at: [0.; 3],
        now: 0,
        speed: 0.
    },
    |was, g, out| {
        let p = &g.player;
        let at = [p.x, p.y, p.z];
        let passed = f64::from(g.always.now - was.now) / 1000.;
        if passed > 0. {
            let far = |i: usize| (at[i] - was.at[i]) * (at[i] - was.at[i]);
            let new = root(far(0) + far(1) + far(2)) / passed;
            // Further than anyone flies is another place.
            if new < 200. {
                was.speed += (new - was.speed) * 0.25;
            }
        }
        (was.at, was.now) = (at, g.always.now);
        // Only wings are worn there and called that.
        let wings = &g.items.armor[1];
        let worn = g.duel.wings != 0;
        if !worn || g.on(GLIDING) && g.duel.gliding == 0 {
            return;
        }
        let left = wings.left as f32 / wings.whole.max(1) as f32;
        out.item_measure(wings.id, wings.kind, left, (left * 100.) as i32, "%");
        if left * 100. < g.num(WARN) {
            out.row_in(Some(BAD), "Elytra", "Almost broken");
        }
        if g.duel.gliding != 0 && g.on(SPEED) {
            out.measure(None, "Speed", Fixed(was.speed, 1), "blocks/s");
        }
        let rockets = &g.duel.rockets;
        if g.on(ROCKETS) && rockets.count > 0 {
            out.item(rockets.id, rockets.kind, 1., rockets.count);
        }
    }
);
