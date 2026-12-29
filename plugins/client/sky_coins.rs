// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, Earned, GOOD, Short};

const SESSION: usize = 0;
const HOURLY: usize = 1;
const BITS: usize = 2;
const OTHERS: usize = 3;

kestrel_sdk::plugin!(
    r##"{"id": "sky_coins", "name": "SkyBlock coins", "note": "Your purse and what you earn.", "words": "hypixel skyblock sb purse money bits motes copper profit per hour tracker", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Green is a gain and red a loss.", "reads": ["sky"], "screen": {"icon": "stats", "width": 480, "height": 440}, "settings": [
    {"id": "session", "label": "Earned since you joined", "kind": "toggle", "default": true},
    {"id": "hourly", "label": "Earned in an hour", "kind": "toggle", "default": true},
    {"id": "bits", "label": "Bits", "kind": "toggle", "default": true},
    {"id": "others", "label": "Copper and motes", "kind": "toggle", "default": true},
    {"id": "profit", "label": "Everything you pick up", "kind": "toggle", "default": false},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Things listed", "kind": "slider", "default": 5.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    Earned = Earned::new(),
    |earned, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        // It isn't there while the sidebar shows something else.
        if s.purse > 0. {
            earned.see(s.purse, now);
            out.row("Purse", Short(s.purse));
        }
        let tint = |n: f64| Some(if n < 0. { BAD } else { GOOD });
        if g.on(SESSION) && earned.sum != 0. {
            out.row_in(tint(earned.sum), "Earned", Short(earned.sum));
        }
        if let Some(pace) = earned.hourly(now).filter(|p| g.on(HOURLY) && *p != 0.) {
            out.row_in(tint(pace), "In an hour", Short(pace));
        }
        if g.on(BITS) && s.bits > 0 {
            out.row("Bits", Short(s.bits.into()));
        }
        for (name, count) in [("Copper", s.copper), ("Motes", s.motes)] {
            if g.on(OTHERS) && count > 0 {
                out.row(name, Short(count.into()));
            }
        }
    }
);
