// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const PLAYERS: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "address", "name": "Server address", "note": "The server you are playing on.", "words": "ip server name host", "group": "HUD", "nameless": true, "look": ["size", "word", "back", "color", "shadow"], "reads": ["server"], "settings": [
    {"id": "players", "label": "Show how many are online", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        if g.server.on != 0 {
            out.row("Server", g.server.address.str());
            if g.on(PLAYERS) {
                out.row("Players", g.server.players);
            }
        }
    }
);
