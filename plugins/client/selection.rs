// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
const COLOR: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "selection", "name": "WorldEdit selection", "note": "An outline around what you selected, on servers that have WorldEdit. It tells the server that you can show it.", "words": "worldedit cui we", "group": "World", "changes": ["selection"], "settings": [
    {"id": "color", "label": "Color", "kind": "color", "default": "#ff5a5a"}
]}"##,
    () = (),
    |_, g, out| {
        out.set("selection", g.num(COLOR) + 1.);
    }
);
