// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Kestrel itself writes the messages. See crates/bridge/src/says.rs.
kestrel_sdk::plugin!(
    r##"{"id": "good_game", "name": "Good game", "note": "Says gg when a match ends, wishes luck when it begins, and tips on Hypixel. A server's rules may forbid it.", "words": "autogg auto gg gl glhf tip autotip", "group": "Chat", "changes": ["speaks"], "settings": [
    {"id": "ends", "label": "When a match ends", "kind": "toggle", "default": true},
    {"id": "end", "label": "Say", "kind": "text", "default": "gg", "needs": ["ends"]},
    {"id": "begins", "label": "When a match begins", "kind": "toggle", "default": false},
    {"id": "begin", "label": "Say", "kind": "text", "default": "Good luck, have fun!", "needs": ["begins"]},
    {"id": "wait", "label": "Wait first", "kind": "slider", "default": 1.0, "min": 0, "max": 5, "step": 0.5, "unit": " s"},
    {"id": "tips", "label": "Tip everyone on Hypixel", "note": "Every 15 minutes, for the players who bought a booster.", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, _, out| out.set("speaks", 1.)
);
