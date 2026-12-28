// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Kestrel itself keeps the command that the server offers. See crates/bridge/src/says.rs.
kestrel_sdk::plugin!(
    r##"{"id": "play_again", "name": "Play again", "note": "Joins another match of the game you just played when you press a key. It works on servers that ask in the chat whether you want to play again, such as Hypixel.", "words": "requeue queue next game hypixel skywars bedwars", "group": "Chat", "changes": ["speaks"], "settings": [
    {"id": "again", "label": "Play again", "kind": "key", "default": 36}
]}"##,
    () = (),
    |_, _, out| out.set("speaks", 1.)
);
