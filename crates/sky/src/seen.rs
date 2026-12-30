//! What the game shows, as plugins see it.
use crate::{Thing, text};
use kestrel_plugins::live;
use std::{collections::HashMap, sync::Arc};

pub type Place = [f64; 3];
pub type Cell = [i32; 3];

/// A kind of block without `minecraft:`, and how it stands, such as `powered=true,face=floor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub state: String,
}
impl Block {
    /// Its name, with or without a color or another word in front, or how it stands.
    pub fn is(&self, part: &str) -> bool {
        let front = self.name.strip_suffix(part);
        front.is_some_and(|f| f.is_empty() || f.ends_with('_'))
            || self.state.split(',').any(|s| s == part)
    }
    pub fn none(&self) -> bool {
        self.name.is_empty() || self.name.ends_with("air")
    }
    /// A player can stand in it.
    pub fn free(&self) -> bool {
        const FREE: &[&str] = &[
            "_carpet",
            "_button",
            "_sapling",
            "torch",
            "_rail",
            "_sign",
            "_tulip",
            "_pressure_plate",
            "fern",
            "_mushroom",
            "_banner",
            "_head",
            "_skull",
        ];
        const ALSO: &[&str] = &[
            "rail",
            "redstone_wire",
            "lever",
            "ladder",
            "vine",
            "short_grass",
            "tall_grass",
            "grass",
            "dead_bush",
            "poppy",
            "dandelion",
            "water",
            "lava",
            "fire",
            "snow",
            "repeater",
            "comparator",
            "tripwire",
            "tripwire_hook",
            "flower_pot",
            "sugar_cane",
            "wheat",
            "carrots",
            "potatoes",
            "nether_wart",
            "cobweb",
        ];
        self.none()
            || ALSO.contains(&&*self.name)
            || FREE.iter().any(|f| self.name.ends_with(f)) && self.name != "red_mushroom_block"
    }
}
pub trait World {
    /// Nothing has a name where the world isn't known.
    fn block(&self, at: Cell) -> Block;
}

/// A creature, player, armor stand or thing that lies around.
#[derive(Clone, Debug, Default)]
pub struct Being {
    pub id: u32,
    /// Such as zombie, player, armor_stand or item.
    pub kind: String,
    /// Written above it, without colors.
    pub name: String,
    pub at: Place,
    pub wide: f32,
    pub high: f32,
    pub health: f32,
    /// What it wears from the head down, and holds. Heads come with their picture.
    pub gear: Vec<Arc<Thing>>,
    pub unseen: bool,
    /// Where it looks in degrees, or how often the thing in a frame is turned, from 0 to 7.
    pub turn: f32,
    /// The color in the middle of a map in a frame, by the game's number for it.
    pub ink: u8,
}
impl Being {
    pub fn middle(&self) -> Place {
        let [x, y, z] = self.at;
        [x, y + f64::from(self.high) / 2., z]
    }
    pub fn player(&self) -> bool {
        self.kind == "player"
    }
    /// Whether something it wears or holds has this in its picture.
    pub fn skin(&self, part: &str) -> bool {
        !part.is_empty() && self.gear.iter().any(|t| t.skin.contains(part))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Me {
    pub name: String,
    pub at: Place,
    /// In degrees, 0 is south and 90 is west.
    pub yaw: f32,
    pub pitch: f32,
    pub high: f32,
    pub sneaks: bool,
    pub ground: bool,
    /// A place of the hotbar.
    pub held: usize,
    pub health: f32,
    pub most: f32,
    /// The block under the crosshair.
    pub looks: Option<Cell>,
}
impl Me {
    pub fn eye(&self) -> Place {
        let [x, y, z] = self.at;
        [x, y + f64::from(self.high), z]
    }
    /// One block along the way the player looks.
    pub fn ahead(&self) -> Place {
        let (yaw, pitch) = (
            f64::from(self.yaw).to_radians(),
            f64::from(self.pitch).to_radians(),
        );
        [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ]
    }
}
pub fn far(a: Place, b: Place) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}
pub fn middle(at: Cell) -> Place {
    at.map(|n| f64::from(n) + 0.5)
}
/// The first block that isn't free along a way, up to so many blocks away.
pub fn ray(world: &dyn World, from: Place, way: Place, most: f64) -> Option<Cell> {
    let mut last = None;
    let steps = (most * 10.) as i32;
    (0..=steps).find_map(|i| {
        let at = cell([0, 1, 2].map(|a| from[a] + way[a] * f64::from(i) / 10.));
        if last.replace(at) == Some(at) || world.block(at).free() {
            return None;
        }
        Some(at)
    })
}
pub fn cell(at: Place) -> Cell {
    at.map(|n| n.floor() as i32)
}

/// One of the server's menus.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Menu {
    pub title: String,
    /// Row by row, without what the player carries.
    pub slots: Vec<Option<Arc<Thing>>>,
}
/// The first slot of a menu, as the game counts them.
pub const MENU: usize = 300;
impl Menu {
    /// All things with their slot, counted from 0.
    pub fn all(&self) -> impl Iterator<Item = (usize, &Thing)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((i, t.as_deref()?)))
    }
    pub fn at(&self, slot: usize) -> Option<&Thing> {
        self.slots.get(slot)?.as_deref()
    }
    pub fn find(&self, name: &str) -> Option<(usize, &Thing)> {
        self.all().find(|(_, t)| t.name == name)
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    Sound {
        name: String,
        at: Place,
        loud: f32,
        pitch: f32,
    },
    Particle {
        kind: String,
        at: Place,
        count: i32,
        speed: f32,
        spread: [f32; 3],
    },
    /// Large letters over the picture.
    Title(String),
    /// The player used what they hold, on a block or a creature or in the air.
    Use {
        block: Option<Cell>,
        being: Option<u32>,
    },
    Attack {
        block: Option<Cell>,
        being: Option<u32>,
    },
    /// A block became another one.
    Changed { at: Cell, from: Block, to: Block },
    /// A creature is gone.
    Gone(u32),
    /// The player wrote this.
    Sent(String),
    /// Something came into the player's things or sacks, and how many.
    Gained(String, i64),
    /// So many coins came into the purse, or left it.
    Coins(f64),
}

/// The map that the player carries in dungeons.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// 128 rows of 128 colors, by the game's numbers for them.
    pub colors: Vec<u8>,
    /// Whether it is the player, where on it from 0 to 128, and where they look in degrees.
    pub people: Vec<(bool, [f32; 2], f32)>,
}

/// The game as it is now.
#[derive(Default)]
pub struct Seen {
    /// Seconds since some moment.
    pub now: f64,
    /// Seconds since 1970, by this computer.
    pub clock: f64,
    /// Milliseconds to the server and back.
    pub ping: f64,
    pub sky: live::Sky,
    pub me: Me,
    pub beings: Vec<Being>,
    /// 36 places from the hotbar's first on, then the armor from the helmet down.
    pub bag: Vec<Option<Arc<Thing>>>,
    pub menu: Option<Menu>,
    /// The slot under the mouse, as the game counts them.
    pub over: Option<usize>,
    /// Lines beside the picture and in the list of players.
    pub board: Vec<String>,
    pub tab: Vec<String>,
    pub below: Vec<String>,
    /// Above the hotbar.
    pub bar: String,
    pub bosses: Vec<(String, f32)>,
    pub chart: Option<Chart>,
    /// The plugins' keys that are down, by their number.
    pub keys: Vec<i32>,
}
impl Seen {
    pub fn on(&self) -> bool {
        self.sky.on != 0
    }
    pub fn island(&self) -> &str {
        self.sky.island.str()
    }
    pub fn area(&self) -> &str {
        self.sky.area.str()
    }
    /// Such as F7 or M3, or empty outside of dungeons.
    pub fn floor(&self) -> &str {
        self.sky.floor.str()
    }
    pub fn held(&self) -> Option<&Thing> {
        self.bag.get(self.me.held)?.as_deref()
    }
    pub fn armor(&self) -> impl Iterator<Item = &Thing> {
        self.bag.iter().skip(36).flatten().map(|t| &**t)
    }
    /// What follows `name` in the first line that starts with it, in the list of players or
    /// beside the picture.
    pub fn line(&self, name: &str) -> &str {
        let mut all = self.tab.iter().chain(&self.board);
        all.find_map(|l| l.trim().strip_prefix(name))
            .unwrap_or("")
            .trim()
    }
    /// The lines below a heading in the list of players, up to the next empty line or heading.
    pub fn part(&self, heading: &str) -> impl Iterator<Item = &str> {
        let from = self.tab.iter().position(|l| l.trim().starts_with(heading));
        let rest = from.map_or(&[][..], |i| &self.tab[i + 1..]);
        let inside = |l: &&String| l.starts_with(' ') && !l.trim().is_empty();
        rest.iter().take_while(inside).map(|l| l.trim())
    }
    /// How many of each item the player carries, by SkyBlock's own names.
    pub fn carried(&self) -> HashMap<String, i64> {
        let mut all = HashMap::new();
        for thing in self.bag.iter().take(36).flatten() {
            let id = thing.id();
            if !id.is_empty() && id != "SKYBLOCK_MENU" {
                *all.entry(id).or_default() += i64::from(thing.count);
            }
        }
        all
    }
    pub fn being(&self, id: u32) -> Option<&Being> {
        self.beings.iter().find(|b| b.id == id)
    }
    /// The creature that a name floats above: the nearest one below it.
    pub fn under(&self, name: &Being) -> Option<&Being> {
        let flat = |b: &Being| (b.at[0] - name.at[0]).hypot(b.at[2] - name.at[2]);
        let fits = |b: &&Being| {
            let up = name.at[1] - b.at[1];
            b.id != name.id
                && !matches!(&*b.kind, "armor_stand" | "item" | "text_display")
                && flat(b) < 1.5
                && (-1.5..6.).contains(&up)
                && b.name != self.me.name
        };
        let all = self.beings.iter().filter(fits);
        all.min_by(|a, b| flat(a).total_cmp(&flat(b)))
    }
    /// The number in a part of the line above the hotbar that has this sign.
    pub fn sign(&self, sign: &str) -> Option<f64> {
        let one = self.bar.split("  ").find(|p| p.contains(sign))?;
        text::num(one)
    }
}
