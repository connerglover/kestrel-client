// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const SHOW: usize = 0;
const COLOR: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "shine", "name": "Enchantment shine", "note": "The color of the shine on enchanted items, armor and potions, or none.", "words": "glint enchant colorizer shiny pots", "group": "View", "changes": ["shine_color"], "settings": [
    {"id": "show", "label": "Show the shine", "kind": "toggle", "default": true},
    {"id": "color", "label": "Color", "kind": "color", "default": "#8040cc", "needs": ["show"]}
]}"##,
    () = (),
    |_, g, out| {
        // The shine only adds light, so black is none at all.
        out.set("shine_color", if g.on(SHOW) { g.num(COLOR) } else { 0. });
    }
);
