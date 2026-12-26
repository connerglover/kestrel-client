// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

// Kestrel itself finds the invites. See crates/bridge/src/says.rs.
kestrel_sdk::plugin!(
    r##"{"id": "invites", "name": "Answer invites", "note": "Accept or decline invites to a party, a duel or a friendship with a key.", "words": "party friend duel accept", "group": "Chat", "changes": ["speaks"], "settings": [
    {"id": "accept", "label": "Accept", "kind": "key", "default": 21},
    {"id": "decline", "label": "Decline", "kind": "key", "default": 49}
]}"##,
    () = (),
    |_, _, out| out.set("speaks", 1.)
);
