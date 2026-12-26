// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;
const EXACT: usize = 6;
const BIOME: usize = 4;
const LIGHT: usize = 8;
const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;
const WAY: usize = 3;
const SHADES: usize = 5;
const PART: usize = 9;
const CHUNKS: usize = 10;
const NETHER: usize = 11;

/// About the color that the ground or water of a biome has.
const BIOMES: [(&str, i32); 16] = [
    ("Ocean", 0x6fa8ff),
    ("River", 0x6fa8ff),
    ("Beach", 0xf2e2a0),
    ("Desert", 0xf2d982),
    ("Savanna", 0xd6c86a),
    ("Mesa", 0xf0965a),
    ("Hell", 0xff7a66),
    ("The End", 0xe6e0a8),
    ("Ice", 0xc9ecff),
    ("Cold", 0xc9ecff),
    ("Frozen", 0xc9ecff),
    ("Mushroom", 0xd8a2d8),
    ("Swamp", 0x9aa86a),
    ("Jungle", 0x5fd45a),
    ("Hills", 0xb9c4b4),
    ("", 0x8fdc78),
];
fn floor(n: f64) -> i32 {
    let whole = n as i32;
    if f64::from(whole) > n {
        whole - 1
    } else {
        whole
    }
}

// The theme puts `way`, `east` and `south` beside the three numbers.
kestrel_sdk::plugin!(
    r##"{"id": "coordinates", "name": "Coordinates", "note": "Where you are in the world.", "words": "coords xyz position location", "group": "HUD", "colors": "The biome has a color of its own, made easier to read on this background.", "reads": ["player", "world"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "x", "label": "X", "kind": "toggle", "default": true},
    {"id": "y", "label": "Y", "note": "How high you are.", "kind": "toggle", "default": true},
    {"id": "z", "label": "Z", "kind": "toggle", "default": true},
    {"id": "way", "label": "Direction", "note": "Which way you face, and whether X and Z go up or down that way.", "kind": "toggle", "default": true},
    {"id": "biome", "label": "Biome", "kind": "toggle", "default": true},
    {"id": "shades", "label": "Biome in its color", "kind": "toggle", "default": true, "needs": ["biome"]},
    {"id": "exact", "label": "Decimals", "kind": "toggle", "default": false},
    {"id": "across", "label": "In one line", "kind": "toggle", "default": false},
    {"id": "light", "label": "Light level", "kind": "toggle", "default": false},
    {"id": "part", "label": "Place in the chunk", "kind": "toggle", "default": false},
    {"id": "chunks", "label": "Chunks drawn", "note": "C, as on the debug screen.", "kind": "toggle", "default": false},
    {"id": "nether", "label": "Place in the other dimension", "note": "Where a portal from here leads, in the Nether or back in the Overworld.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let p = &g.player;
        // Eight ways, and which numbers go up there.
        let turn = ((p.yaw % 360.) + 360.) % 360.;
        let (way, east, south) = [
            ("S", "", "+"),
            ("SW", "-", "+"),
            ("W", "-", ""),
            ("NW", "-", "-"),
            ("N", "", "-"),
            ("NE", "+", "-"),
            ("E", "+", ""),
            ("SE", "+", "+"),
        ][((turn + 22.5) / 45.) as usize % 8];
        let shown = |text: &'static str| if g.on(WAY) { text } else { "" };
        out.row("way", shown(way));
        out.row("east", shown(east));
        out.row("south", shown(south));
        for (setting, name, n) in [(X, "X", p.x), (Y, "Y", p.y), (Z, "Z", p.z)] {
            if !g.on(setting) {
            } else if g.on(EXACT) {
                out.row(name, Fixed(n, 1));
            } else {
                out.row(name, floor(n));
            }
        }
        let (x, z) = (floor(p.x), floor(p.z));
        if g.on(PART) {
            out.row("Chunk", format_args!("{} {}", x & 15, z & 15));
        }
        if g.on(NETHER) && p.dimension == 0 {
            out.row("Nether", format_args!("{} {}", x >> 3, z >> 3));
        } else if g.on(NETHER) && p.dimension == -1 {
            out.row("Overworld", format_args!("{} {}", x * 8, z * 8));
        }
        if g.on(CHUNKS) {
            out.row("C", g.world.chunks);
        }
        if g.on(LIGHT) {
            out.row("Light", g.world.light);
        }
        if g.on(BIOME) {
            let name = g.world.biome.str();
            let tint = BIOMES.iter().find(|b| name.contains(b.0));
            let tint = tint.filter(|_| g.on(SHADES)).map(|b| b.1);
            out.row_in(tint, "Biome", name);
        }
    }
);
