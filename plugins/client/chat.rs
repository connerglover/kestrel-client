// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const TIMES: usize = 0;
const LONG: usize = 1;
const CLEAR: usize = 2;

kestrel_sdk::plugin!(
    r##"{"id": "chat", "name": "Chat", "note": "Messages from other players and the server.", "group": "Game HUD", "on": true, "changes": ["chat_times", "chat_long", "chat_clear"], "settings": [
    {"id": "times", "label": "Show when each message came", "kind": "toggle", "default": false},
    {"id": "long", "label": "Keep far more messages", "kind": "toggle", "default": true},
    {"id": "clear", "label": "Remove the background", "kind": "toggle", "default": false}
]}"##,
    () = (),
    |_, g, out| {
        out.row("on", 1);
        for (setting, change) in [
            (TIMES, "chat_times"),
            (LONG, "chat_long"),
            (CLEAR, "chat_clear"),
        ] {
            if g.on(setting) {
                out.set(change, 1.);
            }
        }
    }
);
