// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

/// In the order of the settings.
const KINDS: [&str; 16] = [
    "loud_explosions",
    "loud_fuses",
    "loud_rain",
    "loud_thunder",
    "loud_steps",
    "loud_hurt",
    "loud_bows",
    "loud_orbs",
    "loud_anvils",
    "loud_doors",
    "loud_portals",
    "loud_endermen",
    "loud_notes",
    "loud_fireworks",
    "loud_pistons",
    "loud_carts",
];

kestrel_sdk::plugin!(
    r##"{"id": "sounds", "name": "Single sounds", "note": "Makes some sounds quieter or louder than the rest. One that is already as loud as the game can play it stays as it is.", "words": "volume audio mute", "group": "World", "changes": ["loud_explosions", "loud_fuses", "loud_rain", "loud_thunder", "loud_steps", "loud_hurt", "loud_bows", "loud_orbs", "loud_anvils", "loud_doors", "loud_portals", "loud_endermen", "loud_notes", "loud_fireworks", "loud_pistons", "loud_carts"], "settings": [
    {"id": "explosions", "label": "Explosions", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "fuses", "label": "TNT and creeper fuses", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "rain", "label": "Rain", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "thunder", "label": "Thunder", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "steps", "label": "Footsteps", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "hurt", "label": "Hurt players", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "bows", "label": "Bows and arrows", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "orbs", "label": "Experience", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "anvils", "label": "Anvils", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "doors", "label": "Doors and chests", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "portals", "label": "Portals", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "endermen", "label": "Endermen", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "notes", "label": "Note blocks", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "fireworks", "label": "Fireworks", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "pistons", "label": "Pistons", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"},
    {"id": "carts", "label": "Minecarts", "kind": "slider", "default": 100.0, "min": 0, "max": 200, "step": 5, "unit": "%"}
]}"##,
    () = (),
    |_, g, out| {
        for (at, kind) in KINDS.iter().enumerate() {
            if g.num(at) != 100. {
                out.set(kind, g.num(at) / 100.);
            }
        }
    }
);
