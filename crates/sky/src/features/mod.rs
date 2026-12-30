//! One file for each plugin, or for a few small ones that belong together.
mod ability;
mod auctions;
mod bazaar;
mod bosses;
mod chat;
mod chocolate;
mod coins;
mod crafts;
mod crimson;
mod diana;
mod dungeon;
mod fights;
mod fishing;
mod foraging;
mod fossils;
mod games;
mod garden;
mod guard;
mod hud;
mod islands;
pub mod items;
mod kuudra;
mod look;
mod loot;
mod map;
mod marks;
mod menus;
mod mines;
mod party;
mod pet;
mod prices;
mod profiles;
mod puzzles;
mod rift;
mod seasons;
mod secrets;
mod slayer;
mod storage;
mod tab;
mod timers;
mod tooltips;
mod warps;

/// What nearly every plugin needs.
mod pre {
    pub(super) use crate::Feature;
    pub use crate::{
        How, Message, Press,
        ctx::*,
        facts::place,
        seen::*,
        text::{self, is, like, long, short, span},
        thing::{TINTS, Thing},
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
        Box::new(puzzles::Puzzles::default()),
        Box::new(fights::Fights::default()),
        Box::new(secrets::Secrets::default()),
        Box::new(kuudra::Kuudra::default()),
        Box::new(bosses::Bosses::default()),
        Box::new(chocolate::Chocolate::default()),
        Box::new(diana::Diana::default()),
        Box::new(foraging::Foraging::default()),
        Box::new(games::Games::default()),
        Box::new(party::Party::default()),
        Box::new(pet::Pet),
        Box::new(party::Scams),
        Box::new(items::Items::default()),
        Box::new(crafts::Crafts::default()),
        Box::new(auctions::Auctions::default()),
        Box::new(warps::Warps::default()),
        Box::new(look::Looks),
        Box::new(crimson::Crimson::default()),
        Box::new(islands::Islands::default()),
        Box::new(rift::Rift::default()),
        Box::new(seasons::Seasons::default()),
        Box::new(profiles::Profiles::default()),
    ]
}
