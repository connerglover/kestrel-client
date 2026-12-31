// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Sparrow itself talks to Discord, since plugins can't. See discord.rs in crates/bridge.
kestrel_sdk::plugin!(
    r##"{"id": "discord", "name": "Discord status", "note": "Your Discord profile says that you play, and for how long. Only the Discord app on this computer hears it.", "words": "rpc rich presence activity", "group": "World", "settings": [
    {"id": "server", "label": "Name the server you are on", "kind": "toggle", "default": false},
    {"id": "skyblock", "label": "What it says on SkyBlock", "kind": "choice", "default": "Nothing more", "choices": ["Nothing more", "Place", "Purse", "Slayer"]},
    {"id": "app", "label": "Number of the app", "note": "From Discord's page for developers. Needed while Sparrow has no app of its own there.", "kind": "text", "default": ""}
]}"##,
    () = (),
    |_, _, _| {}
);
