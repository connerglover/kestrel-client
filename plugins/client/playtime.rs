// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "playtime", "name": "Playtime", "note": "How long you have been playing since you started the game.", "words": "session time played hours", "group": "HUD"}"##,
    () = (),
    |_, g, out| {
        let minutes = g.always.now / 60_000;
        out.row("Played", format_args!("{}:{:02}", minutes / 60, minutes % 60));
    }
);
