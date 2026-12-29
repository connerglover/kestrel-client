// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, Fixed, GOOD, Short};

const TIME: usize = 0;
const LAST: usize = 1;
const COUNT: usize = 2;

struct Was {
    state: i32,
    /// When the boss came, and how long the last one took, in milliseconds.
    from: i32,
    slain: i32,
    took: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "sky_slayer", "name": "Slayer", "note": "Your slayer quest, and how long the boss takes you.", "words": "hypixel skyblock sb revenant tarantula sven voidgloom inferno riftstalker boss timer", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Red means that the boss is there, and green that you won.", "unit": "s", "reads": ["sky"], "screen": {"icon": "trophy", "width": 460, "height": 420}, "settings": [
    {"id": "time", "label": "Time with the boss", "kind": "toggle", "default": true},
    {"id": "last", "label": "Last boss", "kind": "toggle", "default": true},
    {"id": "count", "label": "Bosses since you joined", "kind": "toggle", "default": true},
    {"id": "came", "label": "Time until the boss came", "kind": "toggle", "default": false},
    {"id": "best", "label": "Best time", "kind": "toggle", "default": true},
    {"id": "record", "label": "Say a new best time", "kind": "toggle", "default": true},
    {"id": "soon", "label": "Say that the boss comes soon at", "note": "0 is off.", "kind": "slider", "default": 90.0, "min": 0.0, "max": 99.0, "step": 1.0, "unit": "%"},
    {"id": "spawned", "label": "Say that the boss is there", "kind": "toggle", "default": true},
    {"id": "boss", "label": "Mark your boss", "kind": "toggle", "default": true},
    {"id": "tint", "label": "Color of your boss", "kind": "color", "default": "#ff5555", "needs": ["boss"]},
    {"id": "minis", "label": "Mark minibosses", "kind": "toggle", "default": true},
    {"id": "mini_tint", "label": "Color of minibosses", "kind": "color", "default": "#ffaa00", "needs": ["minis"]},
    {"id": "mini_alert", "label": "Say that a miniboss is there", "kind": "toggle", "default": true},
    {"id": "health", "label": "Health and hits of the boss", "kind": "toggle", "default": true},
    {"id": "wrong", "label": "Warn at the wrong creature", "kind": "toggle", "default": true},
    {"id": "cocoon", "label": "Say that the boss is in a cocoon", "kind": "toggle", "default": true},
    {"id": "beacon", "label": "Voidgloom: beacons", "kind": "toggle", "default": true},
    {"id": "heads", "label": "Voidgloom: heads", "kind": "toggle", "default": true},
    {"id": "laser", "label": "Voidgloom: time of the laser", "kind": "toggle", "default": true},
    {"id": "shield", "label": "Inferno: shield and dagger", "kind": "toggle", "default": true},
    {"id": "pillars", "label": "Inferno: fire pillars", "kind": "toggle", "default": true},
    {"id": "claws", "label": "Riftstalker: twinclaws", "kind": "toggle", "default": true},
    {"id": "steak", "label": "Riftstalker: when to use the steak", "kind": "toggle", "default": true},
    {"id": "effigies", "label": "Riftstalker: effigies", "kind": "toggle", "default": true},
    {"id": "eggs", "label": "Tarantula: eggs", "kind": "toggle", "default": true},
    {"id": "pups", "label": "Sven: souls and pups", "kind": "toggle", "default": true},
    {"id": "boom", "label": "Revenant: explosion", "kind": "toggle", "default": true},
    {"id": "meter", "label": "RNG meter", "kind": "toggle", "default": false},
    {"id": "profit", "label": "Drops and profit", "kind": "toggle", "default": true},
    {"id": "profit_after", "label": "Also without a quest", "kind": "toggle", "default": false, "needs": ["profit"]},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"]},
    {"id": "lines", "label": "Drops listed", "kind": "slider", "default": 5.0, "min": 0.0, "max": 20.0, "step": 1.0},
    {"id": "dear", "label": "Say drops worth more than", "note": "0 is off.", "kind": "slider", "default": 1.0, "min": 0.0, "max": 100.0, "step": 0.5, "unit": "M coins"}
]}"##,
    Was = Was {
        state: 0,
        from: 0,
        slain: 0,
        took: 0,
    },
    |was, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        if s.slayer_state == 2 && was.state != 2 {
            was.from = now;
        }
        if s.slain != was.slain {
            if s.slain > was.slain && was.from > 0 {
                was.took = now - was.from;
            }
            was.slain = s.slain;
        }
        was.state = s.slayer_state;
        if s.slayer_state == 0 {
            return;
        }
        let tier = ["", " I", " II", " III", " IV", " V"];
        let tier = tier.get(s.slayer_tier as usize).unwrap_or(&"");
        let name = s.slayer.str();
        match s.slayer_state {
            2 => out.row_in(Some(BAD), name, "Boss"),
            3 => out.row_in(Some(GOOD), name, "Slain"),
            _ if s.slayer_need > 0 => {
                let left = Short((s.slayer_need - s.slayer_have).into());
                out.row(name, format_args!("{left} left"));
            }
            _ => out.row(name, "Started"),
        }
        if !tier.is_empty() {
            out.row("Tier", tier.trim_start());
        }
        let took = |ms: i32| Fixed(f64::from(ms) / 1000., 1);
        if g.on(TIME) && s.slayer_state == 2 {
            out.measure(None, "Time", took(now - was.from), "s");
        }
        if g.on(LAST) && was.took > 0 {
            out.measure(None, "Last boss", took(was.took), "s");
        }
        if g.on(COUNT) && s.slain > 0 {
            out.row("Bosses", s.slain);
        }
    }
);
