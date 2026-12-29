// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, GOOD, Span, WARN};

const PESTS: usize = 0;
const WAIT: usize = 1;
const VISITORS: usize = 2;
const CONTEST: usize = 3;
const AWAY: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sky_garden", "name": "Garden", "note": "Pests, visitors and the next farming contest.", "words": "hypixel skyblock sb pest vacuum visitor jacob farming crops copper", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "colors": "Yellow and red mean that something waits for you.", "reads": ["sky"], "settings": [
    {"id": "pests", "label": "Pests", "kind": "toggle", "default": true},
    {"id": "wait", "label": "Time until pests can come", "kind": "toggle", "default": true},
    {"id": "visitors", "label": "Visitors", "kind": "toggle", "default": true},
    {"id": "contest", "label": "Farming contest", "kind": "toggle", "default": true},
    {"id": "away", "label": "Show the contest everywhere", "note": "Otherwise only in the garden", "kind": "toggle", "default": false}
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
