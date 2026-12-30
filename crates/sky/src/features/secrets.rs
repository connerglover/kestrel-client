//! Secrets of the Catacombs: what was taken, and the player's own places and routes.
//!
//! No list of secrets comes with Kestrel. It learns each room from what the player finds in it, and
//! keeps that for the next time. Someone who wants to know them all lets their computer get the
//! notes of Skyblocker's people about a room when they come into it.
use super::pre::*;

#[derive(Default)]
pub struct Secrets {
    room: String,
    /// What was taken in this room, as places in it.
    taken: BTreeSet<Cell>,
    /// What the player did just now, in the world, and when.
    fresh: Vec<(Cell, f64, bool)>,
    /// The way that is being recorded.
    way: Option<Vec<Cell>>,
    items: BTreeMap<u32, Cell>,
    bats: BTreeMap<u32, Cell>,
    /// Everything that is known about this room, in the world.
    known: Vec<Known>,
    /// What was done of it, for each room: single steps and whole secrets.
    done: BTreeMap<String, BTreeSet<(bool, usize)>>,
    /// The secret that was taken last, in case its chest was locked.
    last: Option<usize>,
}
/// One step to a secret.
#[derive(Debug, PartialEq)]
struct Known {
    /// It can belong to several of them.
    numbers: Vec<usize>,
    name: String,
    sort: String,
    at: Cell,
}
/// Rooms whose file has another name than the room, or another number of secrets.
const FILES: &[(&str, &str)] = &[
    ("Dino Site", "l-shape/dino-dig-site-4"),
    ("Higher Blaze", "puzzle/blaze-room-1-high"),
    ("Lava Pit", "1x1/lava-pool-3"),
    ("Lower Blaze", "puzzle/blaze-room-1-low"),
    ("Mines", "2x2/mithril-cave-10"),
    ("New Trap", "trap/trap-very-hard-3"),
    ("Old Trap", "trap/trap-hard-4"),
    ("Pipes", "1x4/sewer-7"),
    ("Pirate", "l-shape/draw-bridge-6"),
    ("Rail Track", "1x1/mini-rail-track-3"),
    ("Rails", "2x2/rail-track-9"),
    ("Rare Pillars", "1x1/pillars-1"),
    ("Redstone Crypt", "1x1/redstone-skull-3"),
    ("Silver Sword", "1x1/silvers-sword-1"),
    ("Small Waterfall", "1x1/waterfall-2"),
    ("Staircase", "1x1/double-stair-3"),
    ("Supertall", "2x2/super-tall-6"),
    ("Tic Tac Toe", "puzzle/tic-tac-toe-1"),
    ("Withermancer", "l-shape/withermancers-4"),
];
fn file(about: &crate::rooms::About) -> Option<String> {
    if let Some(one) = FILES.iter().find(|f| f.0 == about.name) {
        return Some(one.1.into());
    }
    if about.max_secrets == 0 {
        return None;
    }
    let shape = if about.shape == "L" {
        "l-shape"
    } else {
        &about.shape
    };
    let words = about.name.to_lowercase();
    let words: Vec<_> = { words.split(|c: char| !c.is_alphanumeric()) }
        .filter(|w| !w.is_empty())
        .collect();
    Some(format!("{shape}/{}-{}", words.join("-"), about.max_secrets))
}
/// The notes about a room as places in the world. They count from one of the room's corners, and
/// it is that corner where chests, levers and heads are where the notes have them.
fn known(notes: &Value, cells: &[[i32; 2]], world: &dyn World) -> Option<Vec<Known>> {
    let edge = |axis: usize| {
        let all = || cells.iter().map(|c| c[axis] * 32 - 200);
        Some((all().min()?, all().max()? + 30))
    };
    let ((west, east), (north, south)) = (edge(0)?, edge(1)?);
    let turned = |turn: usize, [x, y, z]: Cell| match turn {
        0 => [west + x, y, north + z],
        1 => [east - z, y, north + x],
        2 => [west + z, y, south - x],
        _ => [east - x, y, south - z],
    };
    let all: Vec<_> = { notes["secrets"].as_array()?.iter() }
        .filter_map(|s| {
            let name = s["secretName"].as_str()?;
            let (numbers, name) = name.split_once(" - ").unwrap_or(("", name));
            let at = |axis: &str| Some(s[axis].as_i64()? as i32);
            Some(Known {
                numbers: { numbers.split('/') }
                    .filter_map(|n| n.trim().parse().ok())
                    .collect(),
                name: name.into(),
                sort: s["category"].as_str()?.into(),
                at: [at("x")?, at("y")?, at("z")?],
            })
        })
        .collect();
    let fits = |turn: usize| {
        let right = |k: &&Known| {
            let block = world.block(turned(turn, k.at));
            match &*k.sort {
                "chest" => block.is("chest"),
                "lever" => block.is("lever"),
                _ => block.is("head") || block.is("skull"),
            }
        };
        let sure = |k: &&Known| ["chest", "lever", "wither"].contains(&&*k.sort);
        let count = all.iter().filter(sure).count();
        (all.iter().filter(sure).filter(right).count(), count)
    };
    let mut best: Vec<_> = (0..4).map(|t| (fits(t), t)).collect();
    best.sort_unstable();
    let ((most, count), turn) = best[3];
    // Another corner that fits as well would be a guess.
    if most == 0 || most * 2 < count || best[2].0.0 == most {
        return None;
    }
    Some(
        all.into_iter()
            .map(|k| Known {
                at: turned(turn, k.at),
                ..k
            })
            .collect(),
    )
}
/// Things that count as a secret when they are picked up.
const ITEMS: &[&str] = &[
    "Healing VIII Splash Potion",
    "Healing Potion VIII Splash Potion",
    "Decoy",
    "Inflatable Jerry",
    "Spirit Leap",
    "Trap",
    "Training Weights",
    "Defuse Kit",
    "Dungeon Chest Key",
    "Treasure Talisman",
    "Revive Stone",
    "Architect's First Draft",
    "Secret Dye",
    "Candycomb",
];
fn word(at: Cell) -> String {
    at.map(|n| n.to_string()).join(",")
}
impl Secrets {
    fn take(&mut self, c: &mut Ctx, at: Cell, kind: &str) {
        self.fresh.push((at, c.now, false));
        if c.on("sound") {
            c.alert_with("", WHITE, "entity.experience_orb.pickup");
        }
        // Things and bats aren't always where the notes have them.
        let (sort, most) = match kind {
            "Chest" => ("chest", 0.5),
            "Lever" => ("lever", 0.5),
            "Essence" => ("wither", 0.5),
            "Bat" => ("bat", 16.),
            _ => ("item", 6.),
        };
        let done = self.done.entry(self.room.clone()).or_default();
        let off = |k: &Known| far(k.at.map(f64::from), at.map(f64::from));
        let near = { self.known.iter().enumerate() }
            .filter(|(i, k)| k.sort == sort && off(k) < most && !done.contains(&(false, *i)))
            .min_by(|a, b| off(a.1).total_cmp(&off(b.1)));
        self.last = None;
        if let Some((i, k)) = near {
            done.insert((false, i));
            if sort != "lever" {
                done.extend(k.numbers.iter().map(|n| (true, *n)));
                self.last = Some(i);
            }
        }
        let rooms = c.rooms;
        let Some((name, own)) = rooms
            .room()
            .and_then(|r| Some((r.about.name.clone(), r.within(at)?)))
        else {
            return;
        };
        self.taken.insert(own);
        if c.on("learn") {
            let all = c.room("places").entry(name).or_insert_with(|| json!({}));
            // Things that lie around don't always lie in the same block.
            let near = all.as_object().is_some_and(|a| {
                a.keys()
                    .filter_map(|k| place(k))
                    .any(|k| far(k.map(f64::from), own.map(f64::from)) < 2.5)
            });
            if !near {
                all[word(own)] = kind.into();
            }
        }
    }
}
impl Feature for Secrets {
    fn id(&self) -> &'static str {
        "sky_secrets"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.floor().is_empty() {
            return;
        }
        self.fresh.retain(|f| c.now - f.1 < 5.);
        if c.on("clicked") {
            for (at, _, locked) in &self.fresh {
                c.cube(*at, if *locked { BAD } else { GOOD }, false);
            }
        }
        // What lay close to the player and is gone now was picked up.
        let near = |b: &&Being| far(b.at, seen.me.at) < 6.;
        let gone: Vec<Cell> = { self.items.iter() }
            .filter(|i| seen.being(*i.0).is_none())
            .map(|i| *i.1)
            .collect();
        for at in gone {
            self.take(c, at, "Item");
        }
        let lies = |b: &&Being| {
            b.kind == "item"
                && ITEMS
                    .iter()
                    .any(|i| b.name.contains(i) || b.gear.iter().any(|t| t.name.contains(i)))
        };
        self.items = { seen.beings.iter() }
            .filter(near)
            .filter(lies)
            .map(|b| (b.id, cell(b.at)))
            .collect();
        self.bats = { seen.beings.iter() }
            .filter(|b| b.kind == "bat")
            .map(|b| (b.id, cell(b.at)))
            .collect();

        let rooms = c.rooms;
        let Some(room) = rooms.room() else {
            return;
        };
        let name = &room.about.name;
        if self.room != *name {
            self.room = name.clone();
            self.taken.clear();
            self.known.clear();
            self.way = None;
        }
        if !c.on("all") {
            self.known.clear();
        } else if self.known.is_empty()
            && let Some(file) = file(&room.about)
        {
            match c.prices.rooms.get(&file) {
                Some(notes) if notes.is_object() => {
                    if c.once("notes", 1.) {
                        self.known = known(notes, &room.cells, c.world).unwrap_or_default();
                    }
                }
                _ => c.net.room(&file, c.now),
            }
        }
        let done = self.done.get(name);
        for (i, k) in self.known.iter().enumerate() {
            let had = |one| done.is_some_and(|d| d.contains(&one));
            if had((false, i)) || !k.numbers.is_empty() && k.numbers.iter().all(|n| had((true, *n)))
            {
                continue;
            }
            let color = match &*k.sort {
                "chest" | "item" | "bat" | "wither" => WARN,
                "fairysoul" => PURPLE,
                _ => BLUE,
            };
            c.cube(k.at, color, true);
            let [x, y, z] = middle(k.at);
            let numbers: Vec<_> = k.numbers.iter().map(ToString::to_string).collect();
            let label = format!("{} {}", numbers.join(" and "), k.name);
            c.label([x, y + 1., z], label.trim(), color);
        }
        let Some(here) = room.within(cell(seen.me.at)) else {
            return;
        };
        if c.hit("record") {
            match self.way.take() {
                Some(way) if way.len() > 1 => {
                    c.room("ways").insert(name.clone(), json!(way));
                    c.say(format!("Kept your route through {name}."));
                }
                Some(_) => c.say("Too short for a route."),
                None => {
                    self.way = Some(vec![here]);
                    c.say(format!(
                        "Recording your route through {name}. Press the key again to end it."
                    ));
                }
            }
        }
        if let Some(way) = &mut self.way
            && way
                .last()
                .is_none_or(|l| far(l.map(f64::from), here.map(f64::from)) >= 2.)
        {
            way.push(here);
        }
        if c.on("places") {
            let known = c
                .room("places")
                .get(name)
                .and_then(Value::as_object)
                .cloned();
            for (at, kind) in known.into_iter().flatten() {
                let Some(own) = place(&at) else {
                    continue;
                };
                let gone = self
                    .taken
                    .iter()
                    .any(|t| far(t.map(f64::from), own.map(f64::from)) < 2.5);
                if !gone && let Some(at) = room.real(own) {
                    c.cube(at, WARN, true);
                    let [x, y, z] = middle(at);
                    c.label([x, y + 1., z], kind.as_str().unwrap_or(""), WARN);
                }
            }
        }
        if c.on("route") {
            let way = self
                .way
                .clone()
                .or_else(|| serde_json::from_value(c.room("ways").get(name)?.clone()).ok());
            let way: Vec<Place> = way
                .into_iter()
                .flatten()
                .filter_map(|at| Some(middle(room.real(at)?)))
                .collect();
            if way.len() > 1 {
                c.mark(Shape::Path(way), GOOD, true);
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if c.seen.floor().is_empty() {
            return;
        }
        match event {
            Event::Use {
                block: Some(at), ..
            } => {
                let block = c.world.block(*at);
                let kind = match &*block.name {
                    "chest" | "trapped_chest" => "Chest",
                    "lever" => "Lever",
                    "player_head"
                    | "player_wall_head"
                    | "skeleton_skull"
                    | "wither_skeleton_skull" => "Essence",
                    _ => return,
                };
                if !self.fresh.iter().any(|f| f.0 == *at) {
                    self.take(c, *at, kind);
                }
            }
            Event::Gone(id) => {
                if let Some(at) = self
                    .bats
                    .remove(id)
                    .filter(|at| far(middle(*at), c.seen.me.at) < 20.)
                {
                    self.take(c, at, "Bat");
                }
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text == "That chest is locked!"
            && let Some(last) = self.fresh.last_mut()
        {
            last.2 = true;
            if let Some(i) = self.last.take()
                && let Some(done) = self.done.get_mut(&self.room)
            {
                done.remove(&(false, i));
                for n in &self.known[i].numbers {
                    done.remove(&(true, *n));
                }
            }
            let at = c.rooms.room().and_then(|r| r.within(last.0));
            self.taken.retain(|t| Some(*t) != at);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let known = c.room("places").clone();
        let ways = c.room("ways").clone();
        if known.is_empty() && ways.is_empty() {
            nothing(out, "Rooms show up here once you found a secret in them.");
            return;
        }
        head(out, &["Room", "Known secrets", "Route"]);
        let rooms: BTreeSet<&String> = known.keys().chain(ways.keys()).collect();
        for room in rooms {
            let n = known
                .get(room)
                .and_then(Value::as_object)
                .map_or(0, |a| a.len());
            let way = if ways.contains_key(room) { "Yes" } else { "" };
            cells(out, None, vec![room.clone(), n.to_string(), way.into()]);
        }
        field(out, "Room", "Forget its secrets");
        field(out, "Room", "Forget its route");
        field(out, "What a friend copied", "Add their rooms");
        button(out, "Copy all rooms");
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        match button {
            "Forget its secrets" => _ = c.room("places").remove(typed.trim()),
            "Forget its route" => _ = c.room("ways").remove(typed.trim()),
            "Copy all rooms" => {
                let all = json!({"places": c.room("places"), "ways": Value::Null});
                let all = json!({"places": all["places"], "ways": c.room("ways")});
                c.copy(all.to_string());
            }
            "Add their rooms" => {
                let Ok(all) = serde_json::from_str::<Value>(typed) else {
                    c.say("That isn't a list of rooms.");
                    return;
                };
                for part in ["places", "ways"] {
                    for (room, new) in all[part].as_object().into_iter().flatten() {
                        c.room(part)
                            .entry(room.clone())
                            .or_insert_with(|| new.clone());
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Blocks, block};

    #[test]
    fn notes_turn_with_the_room() {
        let secret = |name: &str, sort: &str, at: Cell| json!({"secretName": name, "category": sort, "x": at[0], "y": at[1], "z": at[2]});
        let notes = json!({"secrets": [
            secret("1/2 - Superboom", "superboom", [3, 71, 20]),
            secret("1 - Wither Essence", "wither", [6, 69, 22]),
            secret("2 - Chest", "chest", [1, 69, 28]),
        ]});
        let cells = [[1, 0], [1, 1]];
        // West to east is -168 to -138 and north to south -200 to -138.
        for (essence, chest) in [
            ([-162, 69, -178], [-167, 69, -172]),
            ([-160, 69, -194], [-166, 69, -199]),
            ([-146, 69, -144], [-140, 69, -139]),
            ([-144, 69, -160], [-139, 69, -166]),
        ] {
            let mut world = Blocks(BTreeMap::new());
            assert_eq!(known(&notes, &cells, &world), None);
            world.0.insert(essence, block("player_head"));
            world.0.insert(chest, block("trapped_chest"));
            let all = known(&notes, &cells, &world).unwrap();
            assert_eq!((all[1].at, all[2].at), (essence, chest));
            assert_eq!((&*all[0].name, &all[0].numbers), ("Superboom", &vec![1, 2]));
        }
        let about = json!({"name": "Criss-Cross", "shape": "1x1", "maxSecrets": 1});
        let mut about: crate::rooms::About = serde_json::from_value(about).unwrap();
        assert_eq!(file(&about).unwrap(), "1x1/criss-cross-1");
        about.name = "Pipes".into();
        assert_eq!(file(&about).unwrap(), "1x4/sewer-7");
    }
}
