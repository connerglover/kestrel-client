// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;
const EXACT: usize = 0;
const BIOME: usize = 1;
const LIGHT: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "coordinates", "name": "Coordinates", "note": "Where you are in the world.", "group": "HUD", "reads": ["player", "world"], "settings": [
    {"id": "exact", "label": "Show one decimal", "kind": "toggle", "default": false},
    {"id": "biome", "label": "Show the biome", "kind": "toggle", "default": false},
    {"id": "light", "label": "Show the light level", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let p = &g.player;
        let places = if g.on(EXACT) { 1 } else { 0 };
        let down = |n: f64| {
            let whole = n as i64 as f64;
            if places > 0 || whole <= n {
                n
            } else {
                whole - 1.
            }
        };
        let show = |n: f64| Fixed(if places > 0 { n } else { down(n) as i64 as f64 }, places);
        out.row("X", show(p.x));
        out.row("Y", show(p.y));
        out.row("Z", show(p.z));
        if g.on(BIOME) {
            out.row("Biome", g.world.biome.str());
        }
        if g.on(LIGHT) {
            out.row("Light", g.world.light);
        }
    }
);
