//! One file for each plugin, or for a few small ones that belong together.
mod ability;
mod bazaar;
mod chat;
mod coins;
mod dungeon;
mod fishing;
mod garden;
mod guard;
mod hud;
mod loot;
mod map;
mod marks;
mod menus;
mod mines;
mod prices;
mod slayer;
mod storage;
mod tab;
mod timers;
mod tooltips;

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
        Box::new(tab::Tab),
        Box::new(timers::Timers::default()),
        Box::new(ability::Ability::default()),
        Box::new(tooltips::Tooltips),
        Box::new(storage::Storage::default()),
        Box::new(menus::Menus),
        Box::new(bazaar::Bazaar::default()),
        Box::new(coins::Coins::default()),
        Box::new(map::Map::default()),
        Box::new(loot::Loot::default()),
        Box::new(garden::Garden::default()),
        Box::new(mines::Mines::default()),
        Box::new(fishing::Fishing::default()),
    ]
}
