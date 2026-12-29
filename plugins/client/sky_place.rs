// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const ISLAND: usize = 0;
const AREA: usize = 1;
const DATE: usize = 2;
const TIME: usize = 3;
const LEVEL: usize = 4;

kestrel_sdk::plugin!(
    r##"{"id": "sky_place", "name": "SkyBlock place and date", "note": "Where you are, and the time in SkyBlock.", "words": "hypixel skyblock sb island area season calendar", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "island", "label": "Island", "kind": "toggle", "default": true},
    {"id": "area", "label": "Area", "kind": "toggle", "default": true},
    {"id": "date", "label": "Date", "kind": "toggle", "default": true},
    {"id": "time", "label": "Time", "kind": "toggle", "default": true},
    {"id": "level", "label": "SkyBlock level", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        let all = [
            (ISLAND, "Island", s.island.str()),
            (AREA, "Area", s.area.str()),
            (DATE, "Date", s.date.str()),
            (TIME, "Time", s.time.str()),
        ];
        for (setting, name, value) in all {
            if g.on(setting) && !value.is_empty() {
                out.row(name, value);
            }
        }
        if g.on(LEVEL) && s.level > 0 {
            out.row(
                "Level",
                format_args!("{}.{:02}", s.level, (s.level_part * 100.) as i32),
            );
        }
    }
);
