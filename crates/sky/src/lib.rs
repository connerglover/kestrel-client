//! What Sparrow's plugins for Hypixel SkyBlock do. Each of them is a [`Feature`]. They share how
//! menus, prices, marks in the world, alerts and counted things work, and the plugin's own file
//! in `plugins/client` only describes it and its settings.
//!
//! The game says what goes on through [`Sky::tick`], [`Sky::hear`] and [`Sky::open`], and shows
//! what [`Sky::shown`] has. Nothing in here clicks, walks or writes for the player.
mod ctx;
pub mod facts;
pub mod hypixel;
mod keep;
mod net;
pub mod prices;
mod rooms;
mod seen;
pub mod text;
mod thing;
mod value;

mod features;
#[cfg(test)]
mod tests;

pub use ctx::{Alert, Ctx, Line, Look, Mark, Paint, Shape, Shown, Slot};
pub use kestrel_plugins::{Row, live};
pub use seen::{Being, Block, Cell, Chart, Event, Me, Menu, Place, Seen, World};
pub use thing::Thing;

use ctx::Out;
use facts::Facts;
use keep::Keep;
use net::Net;
use prices::Prices;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

/// The settings of the plugins that are on, by the plugin's name.
pub type Settings = BTreeMap<String, BTreeMap<String, Value>>;

/// One plugin.
pub(crate) trait Feature {
    fn id(&self) -> &'static str;
    /// 20 times a second. Marks that aren't made again go away.
    fn tick(&mut self, _: &mut Ctx) {}
    fn hear(&mut self, _: &mut Ctx, _: &Event) {}
    /// A message that no player wrote, without colors and spaces around it.
    fn chat(&mut self, _: &mut Ctx, _: &str) {}
    /// With every tick while one of the server's menus is open.
    fn menu(&mut self, _: &mut Ctx, _: &Menu) {}
    /// Add lines below what an item says.
    fn tip(&mut self, _: &mut Ctx, _: &Thing, _: &mut Vec<Line>) {}
    /// The player clicks into a menu. True stops the click.
    fn click(&mut self, _: &mut Ctx, _: &Press) -> bool {
        false
    }
    /// Whether a message should not show.
    fn hides(&mut self, _: &mut Ctx, _: &Message) -> bool {
        false
    }
    /// The color of a message, from its letters' own on.
    fn tints(&mut self, _: &mut Ctx, _: &Message) -> Option<u32> {
        None
    }
    /// Lines on the HUD, below those of the plugin itself.
    fn rows(&mut self, _: &mut Ctx, _: &mut Vec<Row>) {}
    /// The plugin's own screen, while it is open.
    fn screen(&mut self, _: &mut Ctx, _: &mut Vec<Row>) {}
    /// A button of the screen, and what was typed next to it.
    fn press(&mut self, _: &mut Ctx, _: &str, _: &str) {}
    /// Another island or another server.
    fn arrived(&mut self, _: &mut Ctx) {}
}

/// A message in the chat.
#[derive(Clone, Debug, Default)]
pub struct Message {
    /// Without colors.
    pub text: String,
    /// The player who wrote it, or empty.
    pub by: String,
    /// What shows while the mouse is on it, line by line.
    pub hover: String,
}
/// What to do with a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub hidden: bool,
    pub color: Option<u32>,
}
/// How the player clicks a slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    Left,
    Right,
    Shift,
    Middle,
    /// The key that drops things.
    Drop,
    /// A number key, from 0.
    Number(usize),
    /// Beside the menu, with something in the hand.
    Outside,
}
#[derive(Clone, Debug, Default)]
pub struct Press {
    /// None beside the menu.
    pub slot: Option<usize>,
    pub how: How,
    pub thing: Option<Thing>,
}

/// The plugins that draw a picture of their own, in the order that themes number them.
pub const DRAWN: [&str; 3] = ["sky_map", "sky_mines", "sky_warps"];

pub struct Sky {
    features: Vec<Box<dyn Feature>>,
    seen: Seen,
    settings: Settings,
    facts: Facts,
    prices: Prices,
    keep: Keep,
    net: Net,
    out: Out,
    /// Rows for each plugin, on the HUD and on its screen.
    rows: BTreeMap<&'static str, [Vec<Row>; 2]>,
    open: String,
    keys: Vec<i32>,
    /// The island and server of the last tick.
    was: String,
    /// What the player carried with the last tick, unless a menu was open.
    had: Option<HashMap<String, i64>>,
    purse: Option<f64>,
    rooms: rooms::Rooms,
    /// Its other games.
    pub hypixel: hypixel::Hypixel,
}

impl Sky {
    /// `folder` is Sparrow's own, where counted things and lists from the internet stay.
    pub fn new(folder: &Path) -> Self {
        Self {
            features: features::all(),
            seen: Seen::default(),
            settings: Settings::new(),
            facts: Facts::default(),
            prices: Prices::default(),
            keep: Keep::open(&folder.join("skyblock.json")),
            net: Net::new(&folder.join("skyblock")),
            out: Out::default(),
            rows: BTreeMap::new(),
            open: String::new(),
            keys: Vec::new(),
            was: String::new(),
            had: None,
            purse: None,
            rooms: rooms::Rooms::default(),
            hypixel: hypixel::Hypixel::new(folder),
        }
    }
    /// Whether this plugin does its work here.
    pub fn knows(&self, id: &str) -> bool {
        id == hypixel::ID || self.features.iter().any(|f| f.id() == id)
    }
    /// All plugins that are on, how they are set, and the keys among that.
    pub fn choose(&mut self, settings: Settings, keys: Vec<i32>) {
        self.keys = keys;
        self.hypixel.choose(settings.get(hypixel::ID));
        self.rows.retain(|id, _| settings.contains_key(*id));
        self.settings = settings;
    }
    /// The plugin whose own screen is open, or "".
    pub fn show(&mut self, id: &str) {
        if self.open != id {
            self.open = id.into();
        }
    }
    pub fn seen(&mut self) -> &mut Seen {
        &mut self.seen
    }
    pub fn shown(&mut self) -> &mut Shown {
        &mut self.out.shown
    }
    /// What a plugin has to say on the HUD, and on its own screen.
    pub fn rows(&self, id: &str) -> Option<&[Vec<Row>; 2]> {
        self.rows.get(id)
    }
    pub fn all(&self) -> impl Iterator<Item = (&'static str, &[Vec<Row>; 2])> {
        self.rows.iter().map(|(id, rows)| (*id, rows))
    }
    /// Keys to look at for plugins that are on.
    pub fn watched(&self) -> &[i32] {
        &self.keys
    }

    /// Run something for each plugin that is on.
    fn each(&mut self, world: &dyn World, mut work: impl FnMut(&mut dyn Feature, &mut Ctx)) {
        for f in &mut self.features {
            let id = f.id();
            let Some(set) = self.settings.get(id) else {
                continue;
            };
            let mut ctx = Ctx {
                id,
                now: self.seen.now,
                seen: &self.seen,
                set,
                all: &self.settings,
                facts: &self.facts,
                prices: &self.prices,
                keep: &mut self.keep,
                out: &mut self.out,
                net: &mut self.net,
                rooms: &self.rooms,
                world,
            };
            work(&mut **f, &mut ctx);
        }
    }

    /// 20 times a second, after [`Sky::seen`] has the game as it is now.
    pub fn tick(&mut self, world: &dyn World) {
        if !self.seen.on() {
            if !self.was.is_empty() {
                self.was.clear();
                (self.had, self.purse) = (None, None);
                self.out = Out::default();
                self.rows.clear();
                self.keep.save(true, self.seen.now);
            }
            return;
        }
        self.net.look(&self.settings, self.seen.now);
        if let Some(new) = self.net.facts() {
            self.facts = new;
        }
        self.net.prices(&mut self.prices);
        let count = self.settings.get("sky_prices").and_then(|s| s.get("count"));
        self.prices.quick = count.is_some_and(|c| c == "Selling at once");
        self.keep.profile(self.seen.line("Profile:"));
        let here = format!(
            "{} {}",
            self.seen.sky.island.str(),
            self.seen.line("Server:")
        );
        if here != self.was {
            let first = self.was.is_empty();
            // What the player carries comes a little later.
            (self.had, self.purse) = (None, None);
            self.was = here;
            if !first {
                self.each(world, |f, c| f.arrived(c));
            }
        }
        self.differences(world);
        if self.seen.floor().is_empty() {
            self.rooms.clear();
        } else {
            self.rooms.look(world, seen::cell(self.seen.me.at));
        }
        self.out.shown.marks.clear();
        self.out.shown.slots.clear();
        self.out.shown.hidden.clear();
        self.out.shown.quiet.clear();
        self.out.shown.looks.clear();
        (self.out.shown.locked, self.out.shown.tint) = (false, 0);
        (self.out.shown.still, self.out.shown.clone) = (false, false);
        (self.out.shown.dress, self.out.shown.tips) = (false, None);
        self.out.shown.paints.clear();
        self.out.lines.clear();
        self.each(world, |f, c| {
            f.tick(c);
            let seen = c.seen;
            if let Some(menu) = &seen.menu {
                f.menu(c, menu);
            }
        });
        let mut rows = BTreeMap::new();
        let open = self.open.clone();
        self.each(world, |f, c| {
            let mut both = [Vec::new(), Vec::new()];
            f.rows(c, &mut both[0]);
            if open == f.id() {
                f.screen(c, &mut both[1]);
            }
            rows.insert(f.id(), both);
        });
        self.rows = rows;
        self.keep.save(false, self.seen.now);
    }

    /// What came into the player's things and purse since the last tick.
    fn differences(&mut self, world: &dyn World) {
        let purse = self.seen.sky.purse;
        if purse > 0. {
            let more = self.purse.replace(purse).map_or(0., |was| purse - was);
            if more != 0. {
                self.hear(&Event::Coins(more), world);
            }
        }
        if self.seen.menu.is_some() || self.seen.bag.iter().all(Option::is_none) {
            // Things only move around then.
            self.had = None;
            return;
        }
        let have = self.seen.carried();
        let Some(had) = self.had.replace(have.clone()) else {
            return;
        };
        for (id, n) in have {
            let more = n - had.get(&id).copied().unwrap_or(0);
            if more > 0 {
                self.hear(&Event::Gained(id, more), world);
            }
        }
    }

    pub fn hear(&mut self, event: &Event, world: &dyn World) {
        if self.seen.on() {
            self.each(world, |f, c| f.hear(c, event));
        }
    }
    /// A message came.
    pub fn chat(&mut self, message: &Message, world: &dyn World) -> Said {
        let mut said = Said::default();
        if !self.seen.on() {
            return said;
        }
        let text = message.text.trim();
        let speaker = text::speaker(text);
        let message = &Message {
            by: speaker.map_or(message.by.clone(), |s| s.name.into()),
            ..message.clone()
        };
        if message.by.is_empty() && text.starts_with("[Sacks]") {
            // `+12 Enchanted Cobblestone (Mining Sack)`
            for line in message.hover.lines() {
                let line = line
                    .trim()
                    .strip_prefix('+')
                    .and_then(|l| l.split_once(' '));
                let Some((n, name)) = line else {
                    continue;
                };
                let name = name.rsplit_once(" (").map_or(name, |n| n.0);
                if let (Some(n), Some(id)) = (text::num(n), self.facts.find(name)) {
                    let event = Event::Gained(id.to_string(), n as i64);
                    self.hear(&event, world);
                }
            }
        }
        self.each(world, |f, c| {
            if message.by.is_empty() {
                f.chat(c, text);
            }
            said.hidden |= f.hides(c, message);
            said.color = said.color.or(f.tints(c, message));
        });
        said
    }
    pub fn tip(&mut self, thing: &Thing, world: &dyn World) -> Vec<Line> {
        let mut lines = Vec::new();
        self.out.shown.cut.clear();
        if self.seen.on() {
            self.each(world, |f, c| f.tip(c, thing, &mut lines));
        }
        lines
    }
    /// The answer, when a sign that asks for a number has a sum on it.
    pub fn sign(&self, lines: &[String]) -> Option<String> {
        let first = lines.first()?.trim();
        let on = self.settings.get("sky_items")?.get("signs") == Some(&Value::Bool(true));
        let asks = lines[1..].iter().any(|l| l.contains("^^^"));
        // A minus in front is no sum.
        let sum = first
            .get(1..)?
            .contains(['+', '-', '*', 'x', '/', '%', '^']);
        if !on || !self.seen.on() || !asks || !sum {
            return None;
        }
        let n = features::items::sum(first).filter(|n| (0. ..1e15).contains(n))?;
        let text = format!("{n:.1}");
        Some(text.strip_suffix(".0").unwrap_or(&text).into())
    }
    /// True if the click must not go to the server.
    pub fn click(&mut self, press: &Press, world: &dyn World) -> bool {
        let mut stops = false;
        if self.seen.on() {
            self.each(world, |f, c| stops = stops || f.click(c, press));
        }
        stops
    }
    /// The player pressed a button on a plugin's own screen.
    pub fn press(&mut self, id: &str, button: &str, typed: &str) {
        if id == hypixel::ID {
            return self.hypixel.press(button, typed);
        }
        self.each(&Nowhere, |f, c| {
            if f.id() == id {
                f.press(c, button, typed);
            }
        });
    }
    /// Lines of the scoreboard and above the hotbar that a plugin shows in its own way.
    pub fn covered(&self) -> &BTreeSet<String> {
        &self.out.lines
    }
    pub fn close(&mut self) {
        self.keep.save(true, self.seen.now);
    }
}
impl Drop for Sky {
    fn drop(&mut self) {
        self.close();
    }
}

/// Where no block is known.
pub struct Nowhere;
impl World for Nowhere {
    fn block(&self, _: Cell) -> Block {
        Block::default()
    }
}
