// SPDX-License-Identifier: GPL-3.0-only
//! The theme draws it, in place of Minecraft's hearts, its scoreboard and the line above
//! the hotbar. Sparrow adds what those say beyond this.
#![no_std]
use core::fmt;
use kestrel_sdk::live::Span;

const WARN: usize = 1;
const SKILL: usize = 2;

/// All digits of a number, in groups of three.
struct Whole(f64);
impl fmt::Display for Whole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0 as u64;
        let mut by = 1;
        while n / by >= 1000 {
            by *= 1000;
        }
        write!(f, "{}", n / by)?;
        while by > 1 {
            by /= 1000;
            write!(f, ",{:03}", n / by % 1000)?;
        }
        Ok(())
    }
}
fn night(time: &str) -> bool {
    let hour = time.split(':').next().and_then(|h| h.parse().ok());
    let hour = hour.unwrap_or(12) % 12 + if time.ends_with("pm") { 12 } else { 0 };
    !(6..19).contains(&hour)
}

struct Was {
    skills: i32,
    at: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "sky_hud", "name": "SkyBlock HUD", "note": "Bars at the top and a strip along the bottom, in place of hearts and the scoreboard.", "words": "hypixel skyblock sb apec layout health mana purse defense", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "reads": ["sky", "items"], "settings": [
    {"id": "corner", "label": "Hotbar in the corner", "kind": "toggle", "default": true},
    {"id": "warn", "label": "Warnings", "note": "When your inventory is full, or a cookie or god potion ends within an hour", "kind": "toggle", "default": true},
    {"id": "skill", "label": "Skill progress", "note": "For ten seconds after each gain", "kind": "toggle", "default": true},
    {"id": "rest", "label": "Other lines of the scoreboard", "note": "What this HUD doesn't show itself", "kind": "toggle", "default": true},
    {"id": "banner", "label": "Name of a new place", "kind": "toggle", "default": true},
    {"id": "low", "label": "Red picture below", "note": "Of your health. 0 is off.", "kind": "slider", "default": 30.0, "min": 0.0, "max": 90.0, "step": 5.0, "unit": "%"}
]}"##,
    Was = Was { skills: 0, at: 0 },
    |was, g, out| {
        let s = &g.sky;
        let now = g.always.now;
        if s.on == 0 {
            // Joining isn't a gain.
            *was = Was { skills: 0, at: now - 60_000 };
            return;
        }
        let part = |now: i32, most: i32| now as f32 / most.max(1) as f32;
        if s.health_most > 0 {
            // Absorption is on top of the most you can have.
            let most = s.health.max(s.health_most);
            let own = s.health.min(s.health_most);
            out.mark(
                part(own, most),
                "health",
                format_args!("{} / {}", Whole(own.into()), Whole(s.health_most.into())),
            );
            if s.health > own {
                let more = s.health - own;
                out.mark(part(more, most), "extra", format_args!("+{}", Whole(more.into())));
            }
        }
        if s.mana_most > 0 {
            out.mark(
                part(s.mana, s.mana_most).min(1.),
                "mana",
                format_args!("{} / {}", Whole(s.mana.into()), Whole(s.mana_most.into())),
            );
            if s.overflow > 0 {
                out.mark(0., "overflow", format_args!("+{}", Whole(s.overflow.into())));
            }
        }
        for (name, count) in [
            ("Coins", s.purse),
            ("Bits", s.bits.into()),
            ("Defense", s.defense.into()),
        ] {
            if count > 0. {
                out.row(name, Whole(count));
            }
        }
        for (name, text) in [("Place", s.area.str()), ("Date", s.date.str())] {
            if !text.is_empty() {
                out.row(name, text);
            }
        }
        if !s.time.str().is_empty() {
            out.row("Time", s.time.str());
            out.mark(0., if night(s.time.str()) { "moon" } else { "sun" }, "");
        }
        if was.skills != s.skills {
            *was = Was { skills: s.skills, at: now };
        }
        if g.on(SKILL) && now - was.at < 10_000 && !s.skill.str().is_empty() {
            out.mark(s.skill_part, "skill", s.skill.str());
            // Small gains come with a tenth.
            let tenths = (s.skill_gain * 10. + 0.5) as i32;
            if tenths % 10 == 0 || tenths > 1000 {
                out.mark(0., "gain", format_args!("+{}", Whole((tenths / 10).into())));
            } else {
                out.mark(0., "gain", format_args!("+{}.{}", tenths / 10, tenths % 10));
            }
        }
        if g.on(WARN) {
            if g.items.slots.iter().all(|i| i.id != 0) {
                out.mark(0., "full", "Inventory full");
            }
            for (kind, left) in [("cookie", s.cookie), ("potion", s.potion)] {
                if (1..3600).contains(&left) {
                    out.mark(0., kind, Span(left));
                }
            }
        }
        // It shows even before the first values are there, so that nothing jumps.
        out.mark(0., "on", "");
    }
);
