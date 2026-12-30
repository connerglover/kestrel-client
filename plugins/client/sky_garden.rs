// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, GOOD, Span, WARN};

const PESTS: usize = 0;
const WAIT: usize = 1;
const VISITORS: usize = 2;
const CONTEST: usize = 3;
const AWAY: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sky_garden", "name": "Garden", "note": "Pests, visitors and the next farming contest.", "words": "hypixel skyblock sb pest vacuum visitor jacob farming crops copper", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "colors": "Yellow and red mean that something waits for you.", "reads": ["sky"], "screen": {"icon": "stats", "width": 460, "height": 420}, "settings": [
    {"id": "pests", "label": "Pests", "kind": "toggle", "default": true},
    {"id": "wait", "label": "Time until pests can come", "kind": "toggle", "default": true},
    {"id": "visitors", "label": "Visitors", "kind": "toggle", "default": true},
    {"id": "contest", "label": "Farming contest", "kind": "toggle", "default": true},
    {"id": "away", "label": "Show the contest everywhere", "note": "Otherwise only in the garden", "kind": "toggle", "default": false},
    {"id": "list", "label": "What visitors want", "kind": "toggle", "default": true},
    {"id": "crops", "label": "Crops and coins in an hour", "kind": "toggle", "default": true},
    {"id": "weight", "label": "Farming weight in an hour", "kind": "toggle", "default": false},
    {"id": "milestones", "label": "Crop milestones", "kind": "toggle", "default": false},
    {"id": "fortune", "label": "Farming fortune", "kind": "toggle", "default": false},
    {"id": "angle", "label": "Yaw and pitch", "kind": "toggle", "default": false},
    {"id": "lock", "label": "Hold the mouse still", "note": "Press it again to turn freely", "kind": "key", "default": 0},
    {"id": "borders", "label": "Borders of your plot", "kind": "toggle", "default": false},
    {"id": "plots", "label": "Mark plots with pests", "kind": "toggle", "default": true},
    {"id": "composter", "label": "Composter", "kind": "toggle", "default": true},
    {"id": "spray", "label": "Spray", "kind": "toggle", "default": true},
    {"id": "traps", "label": "Traps", "kind": "toggle", "default": true},
    {"id": "bracket", "label": "Place in the contest", "kind": "toggle", "default": true},
    {"id": "medals", "label": "What medals bring at Anita", "kind": "toggle", "default": true},
    {"id": "greenhouse", "label": "Greenhouse", "note": "Open the crop diagnostics once", "kind": "toggle", "default": true},
    {"id": "profit", "label": "Rare drops and profit", "kind": "toggle", "default": true},
    {"id": "span", "label": "Count", "kind": "choice", "default": "This session", "choices": ["This session", "In total"], "needs": ["profit"]},
    {"id": "lines", "label": "Drops listed", "kind": "slider", "default": 4.0, "min": 0.0, "max": 20.0, "step": 1.0, "needs": ["profit"]}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let home = s.island.str() == "Garden";
        if home && g.on(PESTS) {
            // More than three make crops give less.
            let tint = match s.pests {
                0 => GOOD,
                1..=3 => WARN,
                _ => BAD,
            };
            out.row_in(Some(tint), "Pests", s.pests);
        }
        if home && g.on(WAIT) && s.pest_wait > 0 {
            out.row("Next pests", Span(s.pest_wait));
        }
        if home && g.on(VISITORS) {
            let tint = (s.visitors >= 5).then_some(WARN);
            out.row_in(tint, "Visitors", s.visitors);
            if s.next_visitor > 0 {
                out.row("Next visitor", Span(s.next_visitor));
            }
        }
        if g.on(CONTEST) && (home || g.on(AWAY)) && s.contest_left > 0 {
            let on = s.contest_on != 0;
            let name = if on { "Contest ends" } else { "Contest" };
            out.row_in(on.then_some(GOOD), name, Span(s.contest_left));
            if !s.contest.str().is_empty() {
                out.row("Crops", s.contest.str());
            }
        }
    }
);
