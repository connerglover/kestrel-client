// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{News, Wire};

const ARMOR: usize = 0;
const TOTALS: usize = 1;
const PLUGINS: usize = 2;
const STAY: usize = 3;
const NAMES: [&str; 4] = ["helmet is", "chestplate is", "leggings are", "boots are"];
#[derive(Clone, Copy)]
struct Told {
    when: i32,
    news: News,
}
struct Notes {
    /// The last messages, newest first. One without a text is empty.
    told: [Told; 3],
    count: i32,
    /// Until when each worn piece shows, and whether it was low before.
    worn: [(i32, bool); 4],
    begun: bool,
}

kestrel_sdk::plugin!(
    r##"{"id": "notifications", "name": "Notifications", "note": "Short messages in a corner.", "words": "toast popup alerts", "group": "HUD", "look": ["size", "back", "color", "shadow"], "reads": ["items", "news"], "settings": [
    {"id": "armor", "label": "Low armor", "note": "Below 15%", "kind": "toggle", "default": true},
    {"id": "totals", "label": "Totals after a match", "kind": "toggle", "default": true},
    {"id": "plugins", "label": "Plugin problems", "kind": "toggle", "default": true},
    {"id": "stay", "label": "Stay for", "kind": "slider", "default": 4.0, "min": 1, "max": 10, "step": 1, "unit": " s"}
]}"##,
    Notes = Notes {
        told: [Told {
            when: 0,
            news: News::EMPTY
        }; 3],
        count: 0,
        worn: [(0, false); 4],
        begun: false
    },
    |s, g, out| {
        let now = g.always.now;
        let stay = (g.num(STAY) * 1000.) as i32;
        for (i, piece) in g.items.armor.iter().enumerate() {
            let low = piece.whole > 0 && (piece.left * 100) < piece.whole * 15;
            if low && !s.worn[i].1 {
                s.worn[i].0 = now + stay;
            }
            s.worn[i].1 = low;
            if low && g.on(ARMOR) && now < s.worn[i].0 {
                let left = piece.left * 100 / piece.whole;
                out.row("", format_args!("Your {} at {left}%", NAMES[i]));
            }
        }
        if g.news.count != s.count {
            // What came before this plugin was on is old.
            if s.begun {
                s.told = [
                    Told {
                        when: now,
                        news: g.news,
                    },
                    s.told[0],
                    s.told[1],
                ];
            }
            s.count = g.news.count;
        }
        s.begun = true;
        for told in &s.told {
            let wanted = match told.news.kind {
                1 => g.on(TOTALS),
                2 => g.on(PLUGINS),
                _ => false,
            };
            if wanted && now - told.when < stay {
                out.row("", told.news.text.str());
            }
        }
    }
);
