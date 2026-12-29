// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, GOOD, Span};

const EVENT: usize = 0;
const FORGE: usize = 1;
const COOKIE: usize = 2;
const POTION: usize = 3;
const WARN_SOON: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sky_timers", "name": "SkyBlock timers", "note": "Events, your forge, the booster cookie and god potions.", "words": "hypixel skyblock sb forge cookie buff god potion event calendar reminder", "versions": ["26.4.1"], "group": "SkyBlock", "colors": "Green is ready, and red ends soon.", "reads": ["sky"], "settings": [
    {"id": "event", "label": "Events", "kind": "toggle", "default": true},
    {"id": "forge", "label": "Forge", "kind": "toggle", "default": true},
    {"id": "cookie", "label": "Booster cookie", "kind": "toggle", "default": false},
    {"id": "potion", "label": "God potion", "kind": "toggle", "default": false},
    {"id": "warn", "label": "Say when a cookie or potion ends soon", "note": "In the last hour, even when it is hidden", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        if g.on(EVENT) && s.event.left > 0 {
            let tint = (s.event_on != 0).then_some(GOOD);
            out.row_in(tint, s.event.name.str(), Span(s.event.left));
        }
        for one in s
            .forges
            .iter()
            .filter(|f| g.on(FORGE) && !f.name.str().is_empty())
        {
            if one.left > 0 {
                out.row(one.name.str(), Span(one.left));
            } else {
                out.row_in(Some(GOOD), one.name.str(), "Ready");
            }
        }
        for (setting, name, left) in [
            (COOKIE, "Cookie", s.cookie),
            (POTION, "God potion", s.potion),
        ] {
            let soon = left < 3600;
            if left > 0 && (g.on(setting) || soon && g.on(WARN_SOON)) {
                out.row_in(soon.then_some(BAD), name, Span(left));
            }
        }
    }
);
