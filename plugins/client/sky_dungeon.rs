// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::{BAD, GOOD, Span, grade};

const TIME: usize = 0;
const CLEARED: usize = 1;
const SECRETS: usize = 2;
const CRYPTS: usize = 3;
const PUZZLES: usize = 4;
const DEATHS: usize = 5;

kestrel_sdk::plugin!(
    r##"{"id": "sky_dungeon", "name": "Dungeon", "note": "Score, time and secrets of your dungeon run.", "words": "hypixel skyblock sb catacombs f7 m7 master mode s+ rooms crypts puzzles", "versions": ["26.4.1"], "group": "SkyBlock", "on": true, "colors": "Green is enough for an S, and red is bad for the score.", "unit": "%", "reads": ["sky"], "settings": [
    {"id": "time", "label": "Time", "kind": "toggle", "default": true},
    {"id": "cleared", "label": "Cleared", "kind": "toggle", "default": true},
    {"id": "secrets", "label": "Secrets", "kind": "toggle", "default": true},
    {"id": "crypts", "label": "Crypts", "kind": "toggle", "default": true},
    {"id": "puzzles", "label": "Puzzles", "kind": "toggle", "default": true},
    {"id": "deaths", "label": "Deaths", "kind": "toggle", "default": true},
    {"id": "names", "label": "Each puzzle", "kind": "toggle", "default": true},
    {"id": "failed", "label": "Say that a puzzle failed", "kind": "toggle", "default": true},
    {"id": "mimic", "label": "Mimic and prince", "kind": "toggle", "default": true},
    {"id": "milestone", "label": "Milestone", "kind": "toggle", "default": false},
    {"id": "blessings", "label": "Blessings", "kind": "toggle", "default": false},
    {"id": "team", "label": "Classes of your team", "kind": "toggle", "default": false},
    {"id": "twice", "label": "Say that a class is there twice", "kind": "toggle", "default": true},
    {"id": "joined", "label": "Show who joins your party", "kind": "toggle", "default": true},
    {"id": "keys", "label": "Say keys and doors", "kind": "toggle", "default": true},
    {"id": "score", "label": "Say an S and an S+", "kind": "toggle", "default": true},
    {"id": "splits", "label": "Time of each part", "note": "Green is your best.", "kind": "toggle", "default": true},
    {"id": "wait", "label": "Wait for the next run", "kind": "toggle", "default": true}
]}"##,
    () = (),
    |_, g, out| {
        let s = &g.sky;
        if s.on == 0 {
            return;
        }
        if s.floor.str().is_empty() {
            return;
        }
        if s.score > 0 {
            let steps = [(300, "S+"), (270, "S"), (230, "A"), (160, "B"), (100, "C")];
            let mark = steps.iter().find(|m| s.score >= m.0).map_or("D", |m| m.1);
            let tint = Some(grade(s.score, [269, 229, 159]));
            out.row_in(tint, s.floor.str(), format_args!("{} {mark}", s.score));
        } else {
            out.row("Floor", s.floor.str());
        }
        if g.on(TIME) && s.passed > 0 {
            out.row("Time", Span(s.passed));
        }
        let part = |part: f32| (part * 100.) as i32;
        if g.on(CLEARED) {
            out.measure(None, "Cleared", part(s.cleared), "%");
        }
        if g.on(SECRETS) {
            out.measure(None, "Secrets", part(s.secrets), "%");
        }
        // Five of them count towards the score.
        if g.on(CRYPTS) {
            let tint = (s.crypts >= 5).then_some(GOOD);
            out.row_in(tint, "Crypts", s.crypts);
        }
        if g.on(PUZZLES) && s.puzzles > 0 {
            let tint = (s.puzzles_done == s.puzzles).then_some(GOOD);
            out.row_in(
                tint,
                "Puzzles",
                format_args!("{} / {}", s.puzzles_done, s.puzzles),
            );
        }
        if g.on(DEATHS) && s.deaths > 0 {
            out.row_in(Some(BAD), "Deaths", s.deaths);
        }
    }
);
