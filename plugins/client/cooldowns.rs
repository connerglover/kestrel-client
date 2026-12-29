// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
/// The numbers of the items, in the order of the settings.
const ITEMS: [i32; 6] = [368, 322, 373, 332, 344, 385];

struct Was {
    hand: (i32, i32),
    count: i32,
    chosen: i32,
    /// When each was last used, and its kind.
    used: [(i32, i32); 6],
}

kestrel_sdk::plugin!(
    r##"{"id": "cooldowns", "name": "Item cooldowns", "note": "Counts down after you use an item. This version has no waits of its own, so set what your server uses.", "words": "timer pearl ender pearl gapple golden apple", "versions": ["1.8.9"], "group": "HUD", "unit": "s", "reads": ["items", "keys"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "pearl", "label": "Ender pearl", "note": "0 doesn't count.", "kind": "slider", "default": 16.0, "min": 0, "max": 120, "step": 1, "unit": " s"},
    {"id": "apple", "label": "Golden apple", "kind": "slider", "default": 0.0, "min": 0, "max": 120, "step": 1, "unit": " s"},
    {"id": "potion", "label": "Potion", "kind": "slider", "default": 0.0, "min": 0, "max": 120, "step": 1, "unit": " s"},
    {"id": "snowball", "label": "Snowball", "kind": "slider", "default": 0.0, "min": 0, "max": 120, "step": 1, "unit": " s"},
    {"id": "egg", "label": "Egg", "kind": "slider", "default": 0.0, "min": 0, "max": 120, "step": 1, "unit": " s"},
    {"id": "fireball", "label": "Fire charge", "kind": "slider", "default": 0.0, "min": 0, "max": 120, "step": 1, "unit": " s"}
]}"##,
    Was = Was {
        hand: (0, 0),
        count: 0,
        chosen: -1,
        used: [(i32::MIN, 0); 6],
    },
    |was, g, out| {
        let now = g.always.now;
        let hand = &g.items.hand;
        let count = if hand.id == 0 { 0 } else { hand.count };
        // One less in the same place while the button is or was just down. The last one leaves it empty.
        let same = g.items.chosen == was.chosen && (hand.id == was.hand.0 || count == 0);
        let drank = was.hand.0 == 373 && hand.id == 374 && g.items.chosen == was.chosen;
        if (same && count == was.count - 1 || drank) && g.keys.use_item != 0 {
            if let Some(at) = ITEMS.iter().position(|i| *i == was.hand.0) {
                was.used[at] = (now, was.hand.1);
            }
        }
        (was.hand, was.count, was.chosen) = ((hand.id, hand.kind), count, g.items.chosen);
        for (at, (when, kind)) in was.used.iter().enumerate() {
            let whole = g.num(at) * 1000.;
            let left = whole - now.saturating_sub(*when) as f32;
            if *when != i32::MIN && left > 0. {
                let tenths = (left / 100.) as i32;
                out.item_measure(
                    ITEMS[at],
                    *kind,
                    left / whole,
                    format_args!("{}.{}", tenths / 10, tenths % 10),
                    "s",
                );
            }
        }
    }
);
