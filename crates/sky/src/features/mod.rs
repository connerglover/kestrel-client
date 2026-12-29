//! One file for each plugin, or for a few small ones that belong together.
mod chat;
mod dungeon;
mod guard;
mod hud;
mod marks;
mod prices;
mod slayer;

/// What nearly every plugin needs.
mod pre {
    pub(super) use crate::Feature;
    pub use crate::{
        How, Message, Press,
        ctx::*,
        facts::place,
        seen::*,
        text::{self, is, like, long, short, span},
        thing::{RARITIES, TINTS, Thing},
    };
    pub use kestrel_plugins::Row;
    pub use serde_json::{Value, json};
    pub use std::collections::{BTreeMap, BTreeSet};
}

pub fn all() -> Vec<Box<dyn crate::Feature>> {
    vec![
        Box::new(prices::Prices::default()),
        Box::new(guard::Guard::default()),
        Box::new(marks::Marks),
        Box::new(chat::Chat::default()),
        Box::new(hud::Hud::default()),
        Box::new(hud::Stats::default()),
        Box::new(slayer::Slayer::default()),
        Box::new(dungeon::Dungeon::default()),
    ]
}
