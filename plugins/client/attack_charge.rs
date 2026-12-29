// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Fixed, GOOD, grade};

const FULL: usize = 0;
const CRITICAL: usize = 1;
const SECONDS: usize = 2;

struct Was {
    charge: f32,
    now: i32,
    /// How much it grows in a second.
    pace: f32,
}

kestrel_sdk::plugin!(
    r##"{"id": "attack_charge", "name": "Attack charge", "note": "How strong your next hit is.", "words": "cooldown attack indicator strength crit critical 1.9 pvp", "versions": ["26.4.1"], "group": "HUD", "unit": "%", "reads": ["duel"], "colors": "Yellow and red mean that it is weak.", "settings": [
    {"id": "full", "label": "Stay visible at 100", "kind": "toggle", "default": true},
    {"id": "critical", "label": "Say when it would be critical", "kind": "toggle", "default": true},
    {"id": "seconds", "label": "Show the seconds that are left", "kind": "toggle", "default": false}
]}"##,
    Was = Was {
        charge: 1.,
        now: 0,
        pace: 0.
    },
    |was, g, out| {
        let charge = g.duel.charge;
        let passed = (g.always.now - was.now) as f32 / 1000.;
        if charge > was.charge && passed > 0. {
            let pace = (charge - was.charge) / passed;
            was.pace = if was.pace > 0. {
                was.pace * 0.8 + pace * 0.2
            } else {
                pace
            };
        }
        (was.charge, was.now) = (charge, g.always.now);
        let part = (charge * 100.) as i32;
        if part < 100 || g.on(FULL) {
            let tint = Some(grade(part, [90, 60, 30]));
            if g.on(SECONDS) && part < 100 && was.pace > 0. {
                let left = (1. - charge) / was.pace;
                out.measure(tint, "Charge", Fixed(left.into(), 1), "s");
            } else {
                out.measure(tint, "Charge", part, "%");
            }
        }
        if g.on(CRITICAL) && g.duel.critical != 0 {
            out.row_in(Some(GOOD), "Hit", "Critical");
        }
    }
);
