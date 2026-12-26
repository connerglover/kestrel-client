// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, WARN};
const HEALTH: usize = 0;
const EDGE: usize = 1;
const HEALTH_SOUND: usize = 2;
const BLOCKS: usize = 3;
const BLOCKS_SOUND: usize = 4;
const WEAR: usize = 5;
const WEAR_SOUND: usize = 6;
const WORDS: usize = 7;

struct Was {
    low: [bool; 3],
    ring: f32,
    until: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "warnings", "name": "Warnings", "note": "Tells you when your health, your blocks or your armor run low.", "words": "alert low health blocks alarm", "group": "HUD", "colors": "Health is red, the rest is orange.", "reads": ["player", "items"], "changes": ["edge_red", "ring"], "settings": [
    {"id": "health", "label": "Health below", "note": "In half hearts. 0 never warns.", "kind": "slider", "default": 6.0, "min": 0, "max": 20, "step": 1},
    {"id": "edge", "label": "Red corners", "note": "They get stronger the less you have.", "kind": "slider", "default": 60.0, "min": 0, "max": 100, "step": 5, "unit": "%"},
    {"id": "health_sound", "label": "Sound", "kind": "choice", "default": "None", "choices": ["None", "Bell", "Chime", "Low note", "Anvil", "Click"]},
    {"id": "blocks", "under": "Blocks in your hand", "label": "Fewer than", "note": "All of the same kind that you carry. 0 never warns.", "kind": "slider", "default": 16.0, "min": 0, "max": 128, "step": 4},
    {"id": "blocks_sound", "label": "Sound", "kind": "choice", "default": "None", "choices": ["None", "Bell", "Chime", "Low note", "Anvil", "Click"]},
    {"id": "wear", "under": "What you wear and hold", "label": "Uses left below", "note": "In percent. 0 never warns.", "kind": "slider", "default": 10.0, "min": 0, "max": 50, "step": 5, "unit": "%"},
    {"id": "wear_sound", "label": "Sound", "kind": "choice", "default": "None", "choices": ["None", "Bell", "Chime", "Low note", "Anvil", "Click"]},
    {"id": "words", "under": "On the HUD", "label": "Say it in words", "kind": "toggle", "default": true}
]}"##,
    Was = Was {
        low: [false; 3],
        ring: 0.,
        until: 0
    },
    |was, g, out| {
        let p = &g.player;
        let all = p.health + p.absorption;
        let low = p.health > 0. && all < g.num(HEALTH);
        let hand = &g.items.hand;
        // Blocks have the numbers below 256.
        let same = { g.items.slots.iter() }.filter(|s| s.id == hand.id && s.kind == hand.kind);
        let blocks: i32 = same.map(|s| s.count).sum();
        let few = (1..256).contains(&hand.id) && blocks < g.num(BLOCKS) as i32;
        let worn = { g.items.armor.iter().chain([hand]) }
            .any(|i| i.whole > 0 && ((i.left * 100) as f32) < g.num(WEAR) * i.whole as f32);
        if low {
            let part = 1. - all / g.num(HEALTH);
            out.set("edge_red", g.num(EDGE) / 100. * (0.4 + 0.6 * part));
        }
        for (i, (now, sound)) in [
            (low, HEALTH_SOUND),
            (few, BLOCKS_SOUND),
            (worn, WEAR_SOUND),
        ]
        .into_iter()
        .enumerate()
        {
            if now && !was.low[i] && g.num(sound) > 0. {
                (was.ring, was.until) = (g.num(sound), g.always.now + 200);
            }
            was.low[i] = now;
        }
        if g.always.now < was.until {
            out.set("ring", was.ring);
        }
        if g.on(WORDS) {
            if low {
                out.row_in(Some(BAD), "", "Low health");
            }
            if few {
                out.row_in(Some(WARN), "", format_args!("{blocks} blocks left"));
            }
            if worn {
                out.row_in(Some(WARN), "", "Nearly broken");
            }
        }
    }
);
