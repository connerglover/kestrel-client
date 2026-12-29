// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Earned, Fixed, Short, Span, Text, Wire};

const GAIN: usize = 0;
const HOURLY: usize = 1;
const LEFT: usize = 2;
const STAY: usize = 3;

struct Was {
    skill: Text<16>,
    earned: Earned,
    count: i32,
    have: f64,
    at: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "sky_skill", "name": "SkyBlock skills", "note": "What your last skill gained, and how long it takes to the next level.", "words": "hypixel skyblock sb farming mining combat foraging fishing xp per hour", "versions": ["26.4.1"], "group": "SkyBlock", "unit": "%", "reads": ["sky"], "settings": [
    {"id": "gain", "label": "Last gain", "kind": "toggle", "default": true},
    {"id": "hourly", "label": "In an hour", "kind": "toggle", "default": true},
    {"id": "left", "label": "Time to the next level", "kind": "toggle", "default": true},
    {"id": "stay", "label": "Stay visible", "note": "Otherwise it leaves ten seconds after the last gain", "kind": "toggle", "default": false}
]}"##,
    Was = Was {
        skill: <Text<_> as Wire>::EMPTY,
        earned: Earned::new(),
        count: 0,
        have: 0.,
        at: 0,
    },
    |was, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let now = g.always.now;
        let name = s.skill.str();
        if name.is_empty() {
            return;
        }
        if was.skill != s.skill {
            (was.skill, was.earned) = (s.skill, Earned::new());
        }
        if was.count != s.skills {
            (was.count, was.at) = (s.skills, now);
            // It starts over with a new level.
            if s.skill_have < was.have {
                was.earned.skip();
            }
            was.have = s.skill_have;
            was.earned.see(s.skill_have, now);
        }
        if !g.on(STAY) && now - was.at > 10_000 {
            return;
        }
        out.measure(None, name, Fixed(f64::from(s.skill_part) * 100., 1), "%");
        if g.on(GAIN) {
            out.row("Gained", Short(s.skill_gain.into()));
        }
        let Some(pace) = was.earned.hourly(now).filter(|p| *p > 0.) else {
            return;
        };
        if g.on(HOURLY) {
            out.row("In an hour", Short(pace));
        }
        if g.on(LEFT) && s.skill_need > s.skill_have {
            let left = (s.skill_need - s.skill_have) / pace * 3600.;
            out.row("Next level", Span(left as i32));
        }
    }
);
