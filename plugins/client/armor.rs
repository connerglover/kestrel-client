// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const HAND: usize = 0;
const WEAR: usize = 1;

kestrel_sdk::plugin!(
    r##"{"id": "armor", "name": "Armor", "note": "What you wear and hold, and how worn it is.", "group": "HUD", "reads": ["items"], "settings": [
    {"id": "hand", "label": "Show the item in your hand", "kind": "toggle", "default": true},
    {"id": "wear", "label": "Show wear as", "kind": "choice", "default": "Uses left", "choices": ["Uses left", "Percent", "Bar only"]}
]}"##,
    () = (),
    |_, g, out| {
        let hand = g.on(HAND).then_some(&g.items.hand);
        for item in g.items.armor.iter().chain(hand).filter(|i| i.id != 0) {
            let part = if item.whole > 0 {
                item.left as f32 / item.whole as f32
            } else {
                1.
            };
            if item.whole == 0 {
                if item.count > 1 {
                    out.item(item.id, item.kind, part, item.count)
                } else {
                    out.item(item.id, item.kind, part, "")
                }
            } else if g.choice(WEAR) == 0 {
                out.item(item.id, item.kind, part, item.left);
            } else if g.choice(WEAR) == 1 {
                out.item(
                    item.id,
                    item.kind,
                    part,
                    format_args!("{}%", (part * 100.) as i32),
                );
            } else {
                out.item(item.id, item.kind, part, "");
            }
        }
    }
);
