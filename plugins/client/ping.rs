// SPDX-License-Identifier: GPL-3.0-only
#![no_std]

kestrel_sdk::plugin!(
    r##"{"id": "ping", "name": "Ping", "note": "How long the server takes to answer you.", "group": "HUD", "reads": ["server"]}"##,
    () = (),
    |_, g, out| {
        if g.server.on != 0 {
            out.row("Ping", format_args!("{} ms", g.server.ping));
        }
    }
);
