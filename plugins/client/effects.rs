// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{Clock, GRADES};
const NAMES: usize = 0;
const LEVEL: usize = 1;
const TIME: usize = 2;
const LONG: usize = 3;
const SOON: usize = 4;
const ORDER: usize = 5;
const KIND: usize = 7;
/// Slowness, Mining Fatigue, Instant Damage, Nausea, Blindness, Hunger, Weakness, Poison and Wither.
const BAD: [i32; 9] = [2, 4, 7, 9, 15, 17, 18, 19, 20];

/// A name, its level in letters and otherwise as a number.
struct Title<'a>(&'a str, &'a str, i32);
impl core::fmt::Display for Title<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Without a name the level stands alone.
        let level = if self.0.is_empty() {
            self.1.trim_start()
        } else {
            self.1
        };
        write!(f, "{}{level}", self.0)?;
        if self.2 > 0 {
            write!(f, "{}", self.2)
        } else {
            Ok(())
        }
    }
}

// The theme reads `pictures` itself.
kestrel_sdk::plugin!(
    r##"{"id": "effects", "name": "Effects", "note": "Active effects such as Speed, and how long they last.", "words": "potions potion status buffs timer", "group": "HUD", "colors": "Effects that end soon are red.", "reads": ["items"], "look": ["size", "back", "color", "shadow"], "settings": [
    {"id": "names", "label": "Names", "kind": "toggle", "default": true},
    {"id": "level", "label": "Level", "kind": "choice", "default": "II", "choices": ["II", "2", "Hidden"]},
    {"id": "time", "label": "Time left", "kind": "toggle", "default": true},
    {"id": "long", "label": "Effects that don't end", "note": "Such as from a beacon you stay near.", "kind": "toggle", "default": true},
    {"id": "soon", "label": "Red in the last", "kind": "slider", "default": 5.0, "min": 0, "max": 30, "step": 1, "unit": " s", "needs": ["time"]},
    {"id": "order", "label": "Order", "kind": "choice", "default": "As they came", "choices": ["As they came", "Ends first", "Ends last"]},
    {"id": "pictures", "label": "Pictures", "kind": "toggle", "default": true},
    {"id": "kind", "label": "Which", "kind": "choice", "default": "All", "choices": ["All", "Good", "Bad"]}
]}"##,
    () = (),
    |_, g, out| {
        let mut all = g.items.effects;
        match g.choice(ORDER) {
            1 => all.sort_unstable_by_key(|e| e.seconds),
            2 => all.sort_unstable_by_key(|e| -e.seconds),
            _ => {}
        }
        for e in all.iter().filter(|e| e.id != 0 && (g.choice(KIND) == 0 || BAD.contains(&e.id) == (g.choice(KIND) == 2))) {
            // The game itself can't count further than this.
            let endless = e.seconds > 1600;
            if endless && !g.on(LONG) {
                continue;
            }
            let roman = [
                "", "", " II", " III", " IV", " V", " VI", " VII", " VIII", " IX", " X",
            ];
            let name = if g.on(NAMES) { e.name.str() } else { "" };
            let (word, digit) = match (g.choice(LEVEL), e.level) {
                (2, _) | (_, ..=1) => ("", 0),
                (0, level) if (level as usize) < roman.len() => (roman[level as usize], 0),
                (_, level) => (" ", level),
            };
            let title = Title(name, word, digit);
            if !g.on(TIME) {
                out.effect(e.id, &title, "");
            } else if endless {
                out.effect(e.id, &title, "Long");
            } else if e.seconds < g.num(SOON) as i32 {
                out.effect_in(GRADES[3], e.id, &title, Clock(e.seconds));
            } else {
                out.effect(e.id, &title, Clock(e.seconds));
            }
        }
    }
);
