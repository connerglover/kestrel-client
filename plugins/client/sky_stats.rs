// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Short, grade};

const HEALTH: usize = 0;
const DEFENSE: usize = 1;
const MANA: usize = 2;
const REAL: usize = 3;
const PART: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sky_stats", "name": "SkyBlock stats", "note": "Your health, defense and mana in SkyBlock.", "words": "hypixel skyblock sb ehp effective overflow hp intelligence", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Yellow and red mean that it runs out.", "unit": "%", "reads": ["sky"], "settings": [
    {"id": "health", "label": "Health", "kind": "toggle", "default": true},
    {"id": "defense", "label": "Defense", "kind": "toggle", "default": true},
    {"id": "mana", "label": "Mana", "kind": "toggle", "default": true},
    {"id": "real", "label": "Effective health", "note": "How much damage you survive with your defense", "kind": "toggle", "default": false},
    {"id": "part", "label": "As percentages", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let grades = |now: i32, most: i32| grade(now * 100 / most.max(1), [70, 45, 20]);
        let part = |now: i32, most: i32| i64::from(now) * 100 / i64::from(most.max(1));
        if g.on(HEALTH) && s.health_most > 0 {
            let tint = Some(grades(s.health, s.health_most));
            if g.on(PART) {
                out.measure(tint, "Health", part(s.health, s.health_most), "%");
            } else {
                out.row_in(
                    tint,
                    "Health",
                    format_args!(
                        "{} / {}",
                        Short(s.health.into()),
                        Short(s.health_most.into())
                    ),
                );
            }
        }
        if g.on(DEFENSE) && s.defense > 0 {
            out.row("Defense", Short(s.defense.into()));
        }
        if g.on(REAL) && s.health > 0 {
            let real = f64::from(s.health) * (1. + f64::from(s.defense) / 100.);
            out.row("Effective health", Short(real));
        }
        if g.on(MANA) && s.mana_most > 0 {
            let tint = Some(grades(s.mana, s.mana_most));
            if g.on(PART) {
                out.measure(tint, "Mana", part(s.mana, s.mana_most), "%");
            } else {
                out.row_in(
                    tint,
                    "Mana",
                    format_args!("{} / {}", Short(s.mana.into()), Short(s.mana_most.into())),
                );
            }
            if s.overflow > 0 {
                out.row("Overflow", Short(s.overflow.into()));
            }
        }
    }
);
