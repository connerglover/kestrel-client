// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const OWN: usize = 0;
const SIZE: usize = 1;
const BACK: usize = 2;
const SHADOW: usize = 3;
const HUD: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "nametags", "name": "Name tags", "note": "See your own name from behind and size every tag.", "words": "nametag names tag nameplate", "group": "View", "changes": ["own_name", "name_size", "name_back", "name_shadow", "name_hud"], "settings": [
    {"id": "own", "label": "Show your own name", "kind": "toggle", "default": true},
    {"id": "size", "label": "Scale", "kind": "slider", "default": 100.0, "min": 50, "max": 200, "step": 10, "unit": "%"},
    {"id": "back", "label": "Dark plate behind them", "kind": "slider", "default": 25.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "shadow", "label": "Shadow below the letters", "kind": "toggle", "default": false},
    {"id": "hud", "label": "Hide them with the HUD", "note": "When you press F1.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.set("own_name", f32::from(u8::from(g.on(OWN))));
        out.set("name_size", g.num(SIZE) / 100.);
        out.set("name_back", g.num(BACK) / 100.);
        out.set("name_shadow", g.num(SHADOW));
        out.set("name_hud", g.num(HUD));
    }
);
