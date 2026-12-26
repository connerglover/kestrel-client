// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Item, Slot};
const HAND: usize = 0;
const WEAR: usize = 1;
const FIRST: usize = 2;
const COUNT: usize = 6;
const ARROWS: usize = 7;
const TURNED: usize = 8;
const GUARD: usize = 11;

const BOW: i32 = 261;
const ARROW: i32 = 262;

// The theme reads `across` and `shades` itself.
kestrel_sdk::plugin!(
    r##"{"id": "armor", "name": "Armor", "note": "What you wear and hold, and how worn it is.", "words": "armour status durability gear equipment helmet", "group": "HUD", "colors": "Things that are nearly broken are red.", "reads": ["items"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "hand", "label": "Item in your hand", "kind": "toggle", "default": true},
    {"id": "wear", "label": "Show wear as", "kind": "choice", "default": "Uses left", "choices": ["Uses left", "Percent", "Left of all", "Bar only"]},
    {"id": "helmet", "label": "Helmet", "kind": "toggle", "default": true},
    {"id": "chestplate", "label": "Chestplate", "kind": "toggle", "default": true},
    {"id": "leggings", "label": "Leggings", "kind": "toggle", "default": true},
    {"id": "boots", "label": "Boots", "kind": "toggle", "default": true},
    {"id": "count", "label": "Count what you hold everywhere", "note": "All stacks of it that you carry, not only the one in your hand.", "kind": "toggle", "default": false, "needs": ["hand"]},
    {"id": "arrows", "label": "Arrows while you hold a bow", "kind": "toggle", "default": true, "needs": ["hand"]},
    {"id": "turned", "label": "Start with your hand", "kind": "toggle", "default": false},
    {"id": "across", "label": "Side by side", "kind": "toggle", "default": false},
    {"id": "shades", "label": "Color by wear", "note": "From green to red. Otherwise only nearly broken things are red.", "kind": "toggle", "default": false},
    {"id": "guard", "label": "How much it protects you", "note": "In percent, with Protection counted as much as it does on average.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let carried = |fits: &dyn Fn(&Slot) -> bool| -> i32 {
            let all = g.items.slots.iter().filter(|s| fits(s));
            all.map(|s| s.count).sum()
        };
        let mut show = |item: &Item, held: bool| {
            if item.id == 0 {
                return;
            }
            let (id, kind) = (item.id, item.kind);
            if item.whole == 0 {
                let count = if held && g.on(COUNT) {
                    carried(&|s| s.id == id && s.kind == kind)
                } else {
                    item.count
                };
                return if count > 1 {
                    out.item(id, kind, 1., count)
                } else {
                    out.item(id, kind, 1., "")
                };
            }
            let part = item.left as f32 / item.whole as f32;
            match g.choice(WEAR) {
                0 => out.item(id, kind, part, item.left),
                1 => out.item_measure(id, kind, part, (part * 100.) as i32, "%"),
                2 => out.item(id, kind, part, format_args!("{}/{}", item.left, item.whole)),
                _ => out.item(id, kind, part, ""),
            }
            if held && id == BOW && g.on(ARROWS) {
                out.item(ARROW, 0, 1., carried(&|s| s.id == ARROW));
            }
        };
        let hand = |show: &mut dyn FnMut(&Item, bool)| {
            if g.on(HAND) {
                show(&g.items.hand, true);
            }
        };
        if g.on(TURNED) {
            hand(&mut show);
        }
        for n in 0..4 {
            let n = if g.on(TURNED) { 3 - n } else { n };
            if g.on(FIRST + n) {
                show(&g.items.armor[n], false);
            }
        }
        if !g.on(TURNED) {
            hand(&mut show);
        }
        if g.on(GUARD) {
            out.measure(None, "Protection", g.extra.guard, "%");
        }
    }
);
