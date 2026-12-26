// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, WARN};
const LIMIT: usize = 0;
const NEAR: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "build_limit", "name": "Build limit", "note": "How many blocks you can still go up before the map ends.", "words": "height limit bedwars bridge", "group": "HUD", "unit": "blocks", "colors": "Orange close to the limit and red at it.", "reads": ["player"], "settings": [
    {"id": "limit", "label": "Highest place for a block", "note": "Servers don't tell it, so set the one of your map. 255 is the end of a usual world.", "kind": "slider", "default": 255.0, "min": 1, "max": 255, "step": 1},
    {"id": "near", "label": "Only show from", "note": "0 always shows it.", "kind": "slider", "default": 0.0, "min": 0, "max": 64, "step": 1, "unit": " blocks away"}
]}"##,
    () = (),
    |_, g, out| {
        let left = g.num(LIMIT) as i32 - g.player.y as i32 + 1;
        if g.num(NEAR) > 0. && left > g.num(NEAR) as i32 {
            return;
        }
        let tint = match left {
            ..=0 => Some(BAD),
            1..=5 => Some(WARN),
            _ => None,
        };
        let unit = if left == 1 { "block" } else { "blocks" };
        out.measure(tint, "To the limit", left.max(0), unit);
    }
);
