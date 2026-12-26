// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, Fixed, GOOD};
const PICTURE: usize = 0;
const TOOL: usize = 1;
const TIME: usize = 2;
const NUMBER: usize = 3;
const PLACE: usize = 4;

// The theme reads `bar` itself.
kestrel_sdk::plugin!(
    r##"{"id": "block_info", "name": "Block indicator", "note": "The name of the block in front of you, and how far you broke it.", "words": "waila hwyla jade looking at break progress", "group": "HUD", "colors": "Green when what you hold gets something out of the block, and red when it doesn't.", "reads": ["block"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "picture", "label": "Picture", "kind": "toggle", "default": true},
    {"id": "tool", "label": "Say when it needs another tool", "kind": "toggle", "default": true},
    {"id": "time", "label": "Time to break it", "note": "With what you hold.", "kind": "toggle", "default": false},
    {"id": "number", "label": "Its number", "note": "Such as 1:3.", "kind": "toggle", "default": false},
    {"id": "place", "label": "Coordinates", "kind": "toggle", "default": false},
    {"id": "bar", "label": "Bar while breaking", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let b = &g.block;
        if b.id == 0 {
            return;
        }
        if g.on(PICTURE) && b.item > 0 {
            out.item(b.item, b.kind, 1., b.name.str());
        } else {
            out.row("", b.name.str());
        }
        if g.on(TOOL) && b.seconds > 0. {
            if b.drops == 0 {
                out.row_in(Some(BAD), "", "Needs another tool");
            } else if g.on(TIME) {
                out.measure(Some(GOOD), "", Fixed(b.seconds.into(), 1), "s");
            }
        } else if g.on(TIME) && b.seconds >= 0. {
            out.measure(None, "", Fixed(b.seconds.into(), 1), "s");
        }
        if g.on(NUMBER) {
            out.row("", format_args!("{}:{}", b.id, b.kind));
        }
        if g.on(PLACE) {
            out.row("", format_args!("{}, {}, {}", b.x, b.y, b.z));
        }
        if b.broken > 0. {
            out.mark(b.broken, "broken", "");
        }
    }
);
