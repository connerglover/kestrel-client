//! Secrets of the Catacombs: what was taken, and the player's own places and routes.
//!
//! No list of secrets comes with Kestrel, because none is free to use. It learns each room from
//! what the player finds in it, and keeps that for the next time.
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
            self.way = None;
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
