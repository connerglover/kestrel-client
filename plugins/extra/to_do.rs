// SPDX-License-Identifier: GPL-3.0-only
//! Plugins can't save anything, so the list lasts until the game closes.
#![no_std]
use kestrel_sdk::live::{Out, Text, Wire};
const LINES: usize = 0;
const HIDE: usize = 1;
const MOST: usize = 24;

#[derive(Clone, Copy)]
struct Thing {
    id: i32,
    name: Text<96>,
    done: bool,
}
struct List {
    /// The newest is first. An `id` of 0 is an empty place.
    all: [Thing; MOST],
    next: i32,
}

kestrel_sdk::plugin!(
    r##"{"id": "to_do", "name": "To do", "note": "A list for this game. It is empty again when the game closes.", "words": "todo tasks checklist list notes", "group": "HUD", "author": "Kestrel examples", "version": "1.0",
    "sizes": ["wide", "large"], "screen": {"icon": "check", "width": 480, "height": 470, "key": "open"}, "settings": [
    {"id": "lines", "label": "Lines on the HUD", "kind": "slider", "default": 3.0, "min": 1, "max": 6, "step": 1},
    {"id": "hide", "label": "Hide what is done", "kind": "toggle", "default": false},
    {"id": "open", "label": "Key for its screen", "kind": "key", "default": 0}
]}"##,
    List = List {
        all: [Thing { id: 0, name: Text::EMPTY, done: false }; MOST],
        next: 1,
    },
    |s, g, out| {
        if let Some(name) = g.typed("Add")
            && !name.trim().is_empty()
        {
            // The oldest makes room.
            s.all.rotate_right(1);
            s.all[0] = Thing { id: s.next, name: Text::new(name.trim()), done: false };
            s.next += 1;
        }
        if let Some(id) = g.checked()
            && let Some(t) = s.all.iter_mut().find(|t| t.id == id)
        {
            t.done = !t.done;
        }
        if let Some(at) = g.deleted().and_then(|id| s.all.iter().position(|t| t.id == id)) {
            s.all[at..].rotate_left(1);
            s.all[MOST - 1].id = 0;
        }
        let there = |t: &&Thing| t.id != 0;
        let hide = g.on(HIDE);
        let some = s.all.iter().filter(there).filter(|t| !hide || !t.done);
        for t in some.take(g.num(LINES) as usize) {
            out.row("", format_args!("{}{}", if t.done { "Done: " } else { "" }, t.name.str()));
        }
        let list = |out: &mut Out, most: usize| {
            for t in s.all.iter().filter(there).take(most) {
                out.check(t.id, t.name.str(), t.done);
            }
            if s.all[0].id == 0 {
                out.nothing("Nothing left to do.");
            }
        };
        out.widget();
        list(out, 5);
        if g.open() {
            out.screen();
            out.field("What needs doing", "Add");
            list(out, MOST);
        }
    }
);
