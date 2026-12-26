// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const MOUNT: usize = 9;
const FAR: usize = 10;

// The first settings are bits, in the order of the constants in Extras.java.
kestrel_sdk::plugin!(
    r##"{"id": "clutter", "name": "Hide clutter", "note": "Leaves out things that are in the way. Only what you see changes.", "words": "potions bossbar fog clean declutter remove", "group": "View", "changes": ["hide_things", "hide_overlays", "hide_early", "creature_size", "mount_strength", "far_players", "far_creatures", "far_things"], "settings": [
    {"id": "stuck", "label": "Arrows stuck in players", "kind": "toggle", "default": true},
    {"id": "arrows", "label": "Arrows in the ground", "kind": "toggle", "default": true},
    {"id": "stands", "label": "Armor stands", "note": "Those that servers write labels with stay.", "kind": "toggle", "default": false},
    {"id": "frames", "label": "Item frames", "kind": "toggle", "default": false},
    {"id": "skulls", "label": "Heads on the ground and on walls", "kind": "toggle", "default": false},
    {"id": "paintings", "label": "Paintings", "kind": "toggle", "default": false},
    {"id": "dust", "label": "Bits of blocks while breaking them", "kind": "toggle", "default": false},
    {"id": "swirls", "label": "Swirls of your own effects", "note": "In first person.", "kind": "toggle", "default": true},
    {"id": "early", "label": "Your shots until they are out of the way", "note": "Pearls, eggs and arrows show a moment later.", "kind": "toggle", "default": true},
    {"id": "mount", "label": "Visibility of what you ride", "kind": "slider", "default": 100.0, "min": 0, "max": 100, "step": 10, "unit": "%"},
    {"id": "players", "under": "How far they are drawn", "label": "Players", "note": "0 is as far as the game draws them.", "kind": "slider", "default": 0.0, "min": 0, "max": 256, "step": 8, "unit": " blocks"},
    {"id": "creatures", "label": "Creatures", "kind": "slider", "default": 0.0, "min": 0, "max": 256, "step": 8, "unit": " blocks"},
    {"id": "things", "label": "Items and other things", "kind": "slider", "default": 0.0, "min": 0, "max": 256, "step": 8, "unit": " blocks"},
    {"id": "pumpkin", "under": "In front of your eyes", "label": "Pumpkin on your head", "kind": "toggle", "default": false},
    {"id": "portal", "label": "Purple of a portal", "kind": "toggle", "default": false},
    {"id": "water", "label": "Pattern under water", "kind": "toggle", "default": false},
    {"id": "void", "label": "Black sky below sea level", "note": "The sky stays bright however deep you are.", "kind": "toggle", "default": false},
    {"id": "size", "under": "Creatures", "label": "Size", "note": "Not players. Where they can be hit stays the same.", "kind": "slider", "default": 100.0, "min": 25, "max": 200, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        let bits = |from: usize, many: usize| -> f32 {
            let all = (0..many).filter(|i| g.on(from + i));
            all.map(|i| 1 << i).sum::<i32>() as f32
        };
        out.set("hide_things", bits(0, 8));
        out.set("hide_early", g.num(8));
        out.set("mount_strength", g.num(MOUNT) / 100.);
        for (at, change) in ["far_players", "far_creatures", "far_things"]
            .iter()
            .enumerate()
        {
            out.set(change, g.num(FAR + at));
        }
        out.set("hide_overlays", bits(13, 4));
        out.set("creature_size", g.num(17) / 100.);
    }
);
