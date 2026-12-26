// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const LIMIT: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "worn_tool", "name": "Worn gear warning", "note": "Shows what you hold or wear once it is about to break.", "words": "durability break armor alert", "group": "HUD", "reads": ["items"], "settings": [
    {"id": "limit", "label": "Warn below", "kind": "slider", "default": 10.0, "min": 1, "max": 50, "step": 1, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        for item in g.items.armor.iter().chain([&g.items.hand]) {
            if item.id == 0 || item.whole == 0 {
                continue;
            }
            let part = item.left as f32 / item.whole as f32;
            if part * 100. < g.num(LIMIT) {
                out.item(item.id, item.kind, part, item.left);
            }
        }
    }
);
