// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const NONE: usize = 0;
const SAVED: usize = 1;
const OTHERS: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "totems", "name": "Totems", "note": "How many totems you have left, and how many others used up.", "words": "totem of undying pop counter pops crystal 1.9 pvp", "versions": ["26.4.1"], "group": "HUD", "reads": ["duel"], "settings": [
    {"id": "none", "label": "Stay visible at 0", "kind": "toggle", "default": false},
    {"id": "saved", "label": "How many saved you", "kind": "toggle", "default": false},
    {"id": "others", "label": "Totems of others", "note": "Players near you, until they die", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let d = &g.duel;
        if d.totems.count > 0 || g.on(NONE) {
            out.item(d.totems.id, d.totems.kind, 1., d.totems.count);
        }
        if g.on(SAVED) && d.saved > 0 {
            out.row("Saved you", d.saved);
        }
        for one in d.others.iter().filter(|o| o.count > 0 && g.on(OTHERS)) {
            out.row(one.name.str(), one.count);
        }
    }
);
