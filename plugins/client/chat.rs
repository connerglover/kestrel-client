// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

const TIMES: usize = 0;
const LONG: usize = 1;
const CLEAR: usize = 2;
const COMPACT: usize = 3;

kestrel_sdk::plugin!(
    r##"{"id": "chat", "name": "Chat", "note": "Messages from other players and the server.", "words": "messages chat log text", "group": "Game HUD", "on": true, "changes": ["chat_times", "chat_long", "chat_clear", "chat_compact", "chat_stay", "chat_ring", "chat_joins", "chat_awards", "chat_tabs", "chat_faces", "chat_peek"], "settings": [
    {"id": "times", "label": "Show when each message came", "kind": "toggle", "default": false},
    {"id": "long", "label": "Keep far more messages", "kind": "toggle", "default": true},
    {"id": "clear", "label": "Remove the background", "kind": "toggle", "default": false},
    {"id": "compact", "label": "Join repeated messages", "note": "The same message again adds a number to the last one.", "kind": "toggle", "default": true},
    {"id": "stay", "label": "New messages stay for", "note": "0 keeps the newest ones on the screen.", "kind": "slider", "default": 10.0, "min": 0, "max": 60, "step": 1, "unit": " s"},
    {"id": "ring", "label": "Sound when a player writes your name", "kind": "choice", "default": "None", "choices": ["None", "Bell", "Chime", "Low note", "Anvil", "Click"]},
    {"id": "tabs", "label": "Tabs above the open chat", "note": "For players, the server, private messages and your name.", "kind": "toggle", "default": false},
    {"id": "faces", "label": "Faces next to messages", "kind": "toggle", "default": false},
    {"id": "slide", "label": "New messages slide in", "kind": "toggle", "default": true},
    {"id": "joins", "label": "Hide who joins and leaves", "kind": "toggle", "default": false},
    {"id": "awards", "label": "Hide achievements", "kind": "toggle", "default": false},
    {"id": "peek", "label": "Hold to see more messages", "kind": "key", "default": 0}
]}"##,
    () = (),
    |_, g, out| {
        out.row("on", 1);
        for (setting, change) in [
            (TIMES, "chat_times"),
            (LONG, "chat_long"),
            (CLEAR, "chat_clear"),
            (COMPACT, "chat_compact"),
            (6, "chat_tabs"),
            (7, "chat_faces"),
            (9, "chat_joins"),
            (10, "chat_awards"),
        ] {
            if g.on(setting) {
                out.set(change, 1.);
            }
        }
        if g.held(11) {
            out.set("chat_peek", 1.);
        }
        out.set("chat_stay", g.num(4));
        out.set("chat_ring", g.num(5));
    }
);
