// SPDX-License-Identifier: GPL-3.0-only
//! Only its description. Kestrel itself does the work, in `crates/sky`.
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "sky_chat", "name": "SkyBlock chat", "note": "A quieter chat, with colors for each kind, your own rules, and marks where players say they are.", "words": "hypixel skyblock sb filter spam hide messages waypoint coordinates party", "versions": ["26.4.1"], "group": "SkyBlock", "reads": ["sky"], "settings": [
    {"id": "abilities", "label": "Hide abilities", "kind": "toggle", "default": true},
    {"id": "bosses", "label": "Hide what bosses say", "kind": "toggle", "default": false},
    {"id": "sacks", "label": "Hide sacks", "kind": "toggle", "default": false},
    {"id": "warps", "label": "Hide warps and servers", "kind": "toggle", "default": true},
    {"id": "combat", "label": "Hide combos and hits", "kind": "toggle", "default": false},
    {"id": "bank", "label": "Hide steps of the bank and markets", "kind": "toggle", "default": true},
    {"id": "events", "label": "Hide news of events and sales", "kind": "toggle", "default": false},
    {"id": "trees", "label": "Hide what can't be broken", "kind": "toggle", "default": false},
    {"id": "tips", "label": "Hide tips", "kind": "toggle", "default": false},
    {"id": "lobby", "label": "Hide the lobby", "kind": "toggle", "default": true},
    {"id": "puzzler", "label": "Hide what people of the game say", "kind": "toggle", "default": false},
    {"id": "ads", "label": "Hide players who sell, buy and beg", "kind": "toggle", "default": true},
    {"id": "again", "label": "Hide the same again for", "kind": "slider", "default": 5.0, "min": 0.0, "max": 60.0, "step": 1.0, "unit": " s"},
    {"id": "hide", "label": "Also hide", "note": "Words with ; between them. * stands for anything.", "kind": "text", "default": ""},
    {"id": "ring", "label": "Ring for", "note": "Words with ; between them. * stands for anything.", "kind": "text", "default": ""},
    {"id": "colors", "label": "A color for each kind", "kind": "toggle", "default": true},
    {"id": "party", "label": "Party", "kind": "color", "default": "#55aaff", "needs": ["colors"]},
    {"id": "guild", "label": "Guild", "kind": "color", "default": "#55ff88", "needs": ["colors"]},
    {"id": "coop", "label": "Co-op", "kind": "color", "default": "#55ffff", "needs": ["colors"]},
    {"id": "private", "label": "Messages to you", "kind": "color", "default": "#ff88ff", "needs": ["colors"]},
    {"id": "ironman", "label": "Gray for Ironman", "kind": "toggle", "default": false, "needs": ["colors"]},
    {"id": "places", "label": "Mark places that players write", "kind": "toggle", "default": true},
    {"id": "stay", "label": "Marks stay for", "kind": "slider", "default": 3.0, "min": 1.0, "max": 20.0, "step": 1.0, "unit": " min", "needs": ["places"]},
    {"id": "ask", "label": "Show when your party asks something", "note": "Such as !ping or !coords. Nothing is sent until you press the key.", "kind": "toggle", "default": true},
    {"id": "send", "label": "Send the answer", "kind": "key", "default": 0, "needs": ["ask"]}
]}"##,
    () = (),
    |_, _, _| {}
);
