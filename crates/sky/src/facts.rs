//! What SkyBlock's items are made of and where people stand. It comes from two collections that
//! players keep on GitHub, both under the MIT license: NotEnoughUpdates-REPO and SkyHanni-REPO.
//! The player's own computer gets them, see `net.rs`.
use crate::{
    seen::Cell,
    text::{self, clean},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BinaryHeap, HashMap},
    io::{Read, Seek},
};

/// How an item comes to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    #[default]
    Craft,
    Forge,
    Shop,
    Trade,
    Kat,
    /// A creature drops it.
    Drop,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub way: Way,
    pub count: f64,
    pub needs: Vec<(String, f64)>,
    /// The nine places of a crafting table, by their number in `needs` plus 1, or 0.
    pub grid: [u8; 9],
    pub seconds: f64,
    pub coins: f64,
    /// Who sells or drops it.
    pub by: String,
    pub chance: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub name: String,
    pub kind: String,
    pub lore: Vec<String>,
    /// The picture of a head.
    pub skin: String,
    pub ways: Vec<Recipe>,
    pub wiki: String,
    /// Where a person stands: the island's own name, and the place.
    pub at: Option<(String, Cell)>,
    /// What it takes to use it, as the collection says it.
    pub note: String,
}
/// Somewhere on an island that has a name.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    pub at: Cell,
    pub tags: Vec<String>,
}
#[derive(Default)]
struct Node {
    at: Cell,
    next: Vec<(usize, f32)>,
}
/// The ways across an island.
#[derive(Default)]
pub struct Island {
    nodes: Vec<Node>,
    pub spots: Vec<Spot>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub items: BTreeMap<String, Item>,
    /// Files of the collections by their name, such as `sh/SeaCreatures`.
    pub tables: BTreeMap<String, Value>,
    /// Lower case names and the items that have them.
    #[serde(skip)]
    pub names: HashMap<String, String>,
    #[serde(skip)]
    islands: BTreeMap<String, Island>,
    /// Which items need this one.
    #[serde(skip)]
    uses: HashMap<String, Vec<String>>,
    /// The bazaar's names for some of them.
    #[serde(skip)]
    pub goods: HashMap<String, String>,
}

/// `A:2` as A and 2.
fn some(text: &str) -> Option<(String, f64)> {
    let (id, n) = text.rsplit_once(':').unwrap_or((text, "1"));
    (!id.is_empty()).then(|| (id.to_string(), n.parse().unwrap_or(1.)))
}
fn list(all: &Value) -> impl Iterator<Item = &str> {
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}
fn craft(all: &Value) -> Recipe {
    let mut one = Recipe {
        count: all["count"].as_f64().unwrap_or(1.),
        ..Recipe::default()
    };
    let places = ["A1", "A2", "A3", "B1", "B2", "B3", "C1", "C2", "C3"];
    for (i, place) in places.into_iter().enumerate() {
        let Some((id, n)) = all[place].as_str().and_then(some) else {
            continue;
        };
        let at = one
            .needs
            .iter()
            .position(|need| need.0 == id)
            .unwrap_or_else(|| {
                one.needs.push((id, 0.));
                one.needs.len() - 1
            });
        one.needs[at].1 += n;
        one.grid[i] = at as u8 + 1;
    }
    one
}
impl Facts {
    /// One file of an item. Recipes that make something else go to that item with [`Self::end`].
    fn take(&mut self, all: &Value, others: &mut Vec<(String, Recipe)>) {
        let word = |name: &str| all[name].as_str().unwrap_or("");
        let id = word("internalname").to_string();
        if id.is_empty() {
            return;
        }
        let skin = word("nbttag").split_once("textures:[0:{");
        let skin = skin.and_then(|s| s.1.split_once("Value:\"")?.1.split('"').next());
        let mut item = Item {
            name: clean(word("displayname")),
            kind: word("itemid").trim_start_matches("minecraft:").into(),
            lore: list(&all["lore"]).map(clean).collect(),
            skin: skin.unwrap_or("").into(),
            wiki: list(&all["info"]).next().unwrap_or("").into(),
            note: clean(word("crafttext")),
            ..Item::default()
        };
        let place = |name: &str| all[name].as_f64().map(|n| n.floor() as i32);
        if let (Some(x), Some(y), Some(z)) = (place("x"), place("y"), place("z")) {
            item.at = Some((word("island").into(), [x, y, z]));
        }
        if all["recipe"].is_object() {
            item.ways.push(craft(&all["recipe"]));
        }
        for way in all["recipes"].as_array().into_iter().flatten() {
            let word = |name: &str| way[name].as_str().unwrap_or("").to_string();
            let mut one = Recipe {
                count: way["count"].as_f64().unwrap_or(1.),
                ..Recipe::default()
            };
            let mut makes = word("overrideOutputId");
            match way["type"].as_str().unwrap_or("crafting") {
                "crafting" => one = craft(way),
                "forge" => {
                    one.way = Way::Forge;
                    one.needs = list(&way["inputs"]).filter_map(some).collect();
                    one.seconds = way["duration"].as_f64().unwrap_or(0.);
                }
                "npc_shop" => {
                    one.way = Way::Shop;
                    one.by = item.name.clone();
                    one.needs = list(&way["cost"]).filter_map(some).collect();
                    (makes, one.count) = some(&word("result")).unwrap_or_default();
                }
                "trade" => {
                    one.way = Way::Trade;
                    one.by = item.name.clone();
                    one.needs = some(&word("cost")).into_iter().collect();
                    (makes, one.count) = some(&word("result")).unwrap_or_default();
                }
                "katgrade" => {
                    one.way = Way::Kat;
                    one.coins = way["coins"].as_f64().unwrap_or(0.);
                    one.seconds = way["time"].as_f64().unwrap_or(0.);
                    one.needs = some(&word("input")).into_iter().collect();
                    one.needs.extend(list(&way["items"]).filter_map(some));
                    makes = word("output");
                }
                "drops" => {
                    for drop in way["drops"].as_array().into_iter().flatten() {
                        // The plain ones have only a name.
                        let id = drop["id"].as_str().or(drop.as_str()).and_then(some);
                        if let Some((id, count)) = id {
                            let chance = drop["chance"].as_str().unwrap_or("").into();
                            let by = clean(&word("name"));
                            others.push((
                                id,
                                Recipe {
                                    way: Way::Drop,
                                    count,
                                    by,
                                    chance,
                                    ..Recipe::default()
                                },
                            ));
                        }
                    }
                    continue;
                }
                _ => continue,
            }
            if makes.is_empty() || makes == id {
                item.ways.push(one);
            } else {
                others.push((makes, one));
            }
        }
        self.items.insert(id, item);
    }
    /// The files of both collections, packed as GitHub sends them.
    pub fn read(packs: Vec<(&str, impl Read + Seek)>) -> Option<Self> {
        let mut all = Self::default();
        let mut others = Vec::new();
        for (short, pack) in packs {
            let mut pack = zip::ZipArchive::new(pack).ok()?;
            for i in 0..pack.len() {
                let mut file = pack.by_index(i).ok()?;
                let name = file.name().ok()?.into_owned();
                // Below a folder with the name of the collection.
                let Some(name) = name.split_once('/').and_then(|n| n.1.strip_suffix(".json"))
                else {
                    continue;
                };
                let table = name.strip_prefix("constants/");
                let item = short == "neu" && name.starts_with("items/");
                let known = table.is_some_and(|t| !LEFT.contains(&t) && file.size() < 2 << 20);
                if !item && !known {
                    continue;
                }
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes).ok()?;
                // One broken file is no reason to go without the others.
                let Ok(json) = serde_json::from_slice(&bytes) else {
                    continue;
                };
                match table {
                    Some(table) => _ = all.tables.insert(format!("{short}/{table}"), json),
                    None => all.take(&json, &mut others),
                }
            }
        }
        for (id, way) in others {
            if let Some(item) = all.items.get_mut(&id) {
                item.ways.push(way);
            }
        }
        (!all.items.is_empty()).then_some(all)
    }
    /// Make it quick to look things up, after it was read or loaded.
    pub fn ready(mut self) -> Self {
        for (id, item) in &self.items {
            let name = item.name.to_lowercase();
            // Several people and creatures have the name of an item.
            let other = [
                "_NPC",
                "_MONSTER",
                "_SC",
                "_BOSS",
                "_MINIBOSS",
                "_ANIMAL",
                "_MYTHOLOGICAL",
            ];
            let other = other.iter().any(|end| id.ends_with(end));
            if !other || !self.names.contains_key(&name) {
                self.names.insert(name, id.clone());
            }
            for way in &item.ways {
                for (need, _) in &way.needs {
                    self.uses.entry(need.clone()).or_default().push(id.clone());
                }
            }
        }
        for list in self.uses.values_mut() {
            list.dedup();
        }
        for one in self
            .tables
            .get("neu/bazaarstocks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let (Some(id), Some(stock)) = (one["id"].as_str(), one["stock"].as_str()) {
                self.goods.insert(stock.into(), id.into());
            }
        }
        for (name, table) in &self.tables {
            if let Some(name) = name.strip_prefix("sh/island_graphs/") {
                self.islands.insert(name.into(), island(table));
            }
        }
        self.tables
            .retain(|name, _| !name.starts_with("sh/island_graphs/"));
        self
    }
    pub fn empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn table(&self, name: &str) -> &Value {
        const NONE: &Value = &Value::Null;
        self.tables.get(name).unwrap_or(NONE)
    }
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }
    pub fn name(&self, id: &str) -> String {
        if id == "SKYBLOCK_COIN" {
            return "Coins".into();
        }
        let (plain, level) = id.split_once(';').unwrap_or((id, ""));
        match self.items.get(id) {
            // A book has its enchantment only in what it says.
            Some(i) if i.name == "Enchanted Book" => i.lore.first().cloned().unwrap_or_default(),
            Some(i) => i.name.replace("[Lvl {LVL}] ", ""),
            None if level.is_empty() => text::title(plain),
            None => format!(
                "{} {}",
                text::title(plain),
                text::roman(level.parse().unwrap_or(0))
            ),
        }
    }
    /// The item with this name, as the chat and menus write it.
    pub fn find(&self, name: &str) -> Option<&str> {
        let name = name.trim().to_lowercase();
        self.names.get(&name).map(String::as_str)
    }
    pub fn uses(&self, id: &str) -> &[String] {
        self.uses.get(id).map_or(&[], Vec::as_slice)
    }
    /// What the collections call an island.
    pub fn key(&self, name: &str) -> Option<String> {
        let word = name
            .to_uppercase()
            .replace([' ', '-'], "_")
            .replace('\'', "");
        let word = match &*word {
            "" => return None,
            "SPIDERS_DEN" => "SPIDER_DEN",
            "JERRYS_WORKSHOP" => "WINTER",
            "GOLD_MINE" => "GOLD_MINES",
            "MINESHAFT" => "GLACITE_TUNNELS",
            other => other,
        };
        Some(word.into())
    }
    pub fn island(&self, name: &str) -> Option<&Island> {
        self.islands.get(&self.key(name)?)
    }
    pub fn islands(&self) -> impl Iterator<Item = (&String, &Island)> {
        self.islands.iter()
    }
}
/// Files that are large and that nothing here reads, and one whose license is another.
const LEFT: &[&str] = &[
    "animatedskulls",
    "museum_old",
    "george",
    "resource_pack",
    "regexesModern",
    "ContributorList",
    "ErrorManager",
    "ChangedChatErrors",
    "HoppityRabbitTextures",
    "island_graphs/MAIN_LOBBY",
    "community/CommunityTodos",
    "DisabledFeatures",
    "misc/EnforcedConfigValues",
];

/// A place such as `1.5:64:-3` or `1,64,-3`.
pub fn place(text: &str) -> Option<Cell> {
    let mut all = text.split([':', ',']).map(|n| n.trim().parse::<f64>());
    let mut one = || Some(all.next()?.ok()?.floor() as i32);
    Some([one()?, one()?, one()?])
}
fn island(table: &Value) -> Island {
    let all: Vec<_> = table.as_object().into_iter().flatten().collect();
    let number: HashMap<&str, usize> = all
        .iter()
        .enumerate()
        .map(|(i, n)| (n.0.as_str(), i))
        .collect();
    let mut island = Island::default();
    for (_, one) in &all {
        let at = one["Position"].as_str().and_then(place).unwrap_or_default();
        let next = one["Neighbours"].as_object().into_iter().flatten();
        let next =
            next.filter_map(|(to, far)| Some((*number.get(to.as_str())?, far.as_f64()? as f32)));
        island.nodes.push(Node {
            at,
            next: next.collect(),
        });
        if let Some(name) = one["Name"].as_str() {
            let tags = list(&one["Tags"]).map(Into::into).collect();
            island.spots.push(Spot {
                name: clean(name),
                at,
                tags,
            });
        }
    }
    island
}
impl Island {
    pub fn tagged<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Spot> {
        self.spots
            .iter()
            .filter(move |s| s.tags.iter().any(|t| t == tag))
    }
    /// Every place where someone can walk, as far as it is known.
    pub fn steps(&self) -> impl Iterator<Item = Cell> {
        self.nodes.iter().map(|n| n.at)
    }
    fn near(&self, at: Cell) -> Option<usize> {
        let far = |n: &Node| {
            (0..3)
                .map(|i| f64::from(n.at[i] - at[i]).powi(2))
                .sum::<f64>()
        };
        let all = self.nodes.iter().enumerate();
        all.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))
            .map(|n| n.0)
    }
    /// Where to walk, from one place to another. Empty if no way is known.
    pub fn way(&self, from: Cell, to: Cell) -> Vec<Cell> {
        let (Some(start), Some(end)) = (self.near(from), self.near(to)) else {
            return Vec::new();
        };
        let mut best = vec![f32::INFINITY; self.nodes.len()];
        let mut back = vec![usize::MAX; self.nodes.len()];
        let mut open = BinaryHeap::from([Step(0., end)]);
        best[end] = 0.;
        // Backwards, so that the steps come out in the order they are walked.
        while let Some(Step(far, at)) = open.pop() {
            if at == start {
                break;
            }
            if far > best[at] {
                continue;
            }
            for &(next, more) in &self.nodes[at].next {
                let far = far + more;
                if far < best[next] {
                    (best[next], back[next]) = (far, at);
                    open.push(Step(far, next));
                }
            }
        }
        if best[start].is_infinite() {
            return Vec::new();
        }
        let mut way = vec![self.nodes[start].at];
        let mut at = start;
        while at != end {
            at = back[at];
            way.push(self.nodes[at].at);
        }
        way.push(to);
        way
    }
}
/// The shortest comes first.
#[derive(PartialEq)]
struct Step(f32, usize);
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Step {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Cursor, Write};

    pub fn pack(files: &[(&str, Value)]) -> Cursor<Vec<u8>> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, json) in files {
            zip.start_file(
                format!("REPO-main/{name}.json"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(json.to_string().as_bytes()).unwrap();
        }
        let mut done = zip.finish().unwrap();
        done.set_position(0);
        done
    }
    /// A few made-up things in the shape of the real collections.
    pub fn facts() -> Facts {
        let item = |id: &str, name: &str, more: Value| {
            let mut all = json!({"internalname": id, "displayname": name, "itemid": "minecraft:stone", "lore": ["§7First"]});
            all.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            (format!("items/{id}"), all)
        };
        let neu = [
            item("DIAMOND", "§fDiamond", json!({})),
            item(
                "ENCHANTED_DIAMOND",
                "§aEnchanted Diamond",
                json!({"recipe": {"A1": "DIAMOND:32", "A2": "DIAMOND:32", "B1": "DIAMOND:32", "B2": "DIAMOND:32", "B3": "DIAMOND:32"}}),
            ),
            item(
                "PLATE",
                "§9Plate",
                json!({"recipes": [{"type": "forge", "inputs": ["ENCHANTED_DIAMOND:2"], "count": 1, "overrideOutputId": "PLATE", "duration": 3600}]}),
            ),
            item(
                "ANNA_NPC",
                "§9Anna (NPC)",
                json!({"x": 1, "y": 70, "z": -3, "island": "hub", "recipes": [{"type": "npc_shop", "cost": ["SKYBLOCK_COIN:30"], "result": "DIAMOND:2"}]}),
            ),
            item(
                "GHOUL_MONSTER",
                "§cGhoul",
                json!({"recipes": [{"type": "drops", "name": "§cGhoul", "drops": [{"id": "DIAMOND", "chance": "5%"}]}]}),
            ),
            item(
                "SHARPNESS;7",
                "§fEnchanted Book",
                json!({"lore": ["§9Sharpness VII"]}),
            ),
            (
                "constants/bazaarstocks".into(),
                json!([{"stock": "ENCHANTMENT_SHARPNESS_7", "id": "SHARPNESS;7"}]),
            ),
            ("constants/fairy_souls".into(), json!({"hub": ["1,2,3"]})),
        ];
        let graph = json!({
            "0": {"Position": "0:70:0", "Neighbours": {"1": 10.0, "2": 50.0}},
            "1": {"Position": "10:70:0", "Name": "Bank", "Tags": ["area"], "Neighbours": {"0": 10.0, "2": 10.0}},
            "2": {"Position": "10:70:10", "Name": "§6Anna", "Tags": ["npc"], "Neighbours": {"1": 10.0}},
            "9": {"Position": "900:70:0", "Neighbours": {}}
        });
        let neu: Vec<_> = neu.iter().map(|(n, j)| (&**n, j.clone())).collect();
        let sh = [
            ("constants/island_graphs/HUB", graph),
            ("constants/Events", json!({"a": 1})),
        ];
        Facts::read(vec![("neu", pack(&neu)), ("sh", pack(&sh))])
            .unwrap()
            .ready()
    }

    #[test]
    fn items_and_their_recipes_are_read() {
        let facts = facts();
        let plate = facts.item("PLATE").unwrap();
        assert_eq!(
            (plate.ways[0].way, plate.ways[0].seconds),
            (Way::Forge, 3600.)
        );
        let craft = &facts.item("ENCHANTED_DIAMOND").unwrap().ways[0];
        assert_eq!(craft.needs, [("DIAMOND".into(), 160.)]);
        assert_eq!(craft.grid, [1, 1, 0, 1, 1, 1, 0, 0, 0]);
        // Who sells and drops something belongs to that item.
        let ways: Vec<_> = facts
            .item("DIAMOND")
            .unwrap()
            .ways
            .iter()
            .map(|w| (w.way, &*w.by))
            .collect();
        assert_eq!(ways, [(Way::Shop, "Anna (NPC)"), (Way::Drop, "Ghoul")]);
        assert_eq!(facts.find("enchanted diamond"), Some("ENCHANTED_DIAMOND"));
        assert_eq!(facts.uses("DIAMOND"), ["ENCHANTED_DIAMOND"]);
        assert_eq!(facts.name("SHARPNESS;7"), "Sharpness VII");
        assert_eq!(
            [facts.name("SOME_THING"), facts.name("LOOTING;4")],
            ["Some Thing", "Looting IV"]
        );
        assert_eq!(facts.goods["ENCHANTMENT_SHARPNESS_7"], "SHARPNESS;7");
        assert_eq!(facts.table("sh/Events")["a"], 1);
        // It stays the same after it was kept in a file.
        let kept: Facts = serde_json::from_slice(&serde_json::to_vec(&facts).unwrap()).unwrap();
        assert_eq!(kept.ready().find("plate"), Some("PLATE"));
    }

    #[test]
    fn ways_lead_around_corners() {
        let facts = facts();
        let hub = facts.island("Hub").unwrap();
        assert_eq!(hub.tagged("npc").next().unwrap().name, "Anna");
        let way = hub.way([0, 71, 0], [11, 70, 10]);
        assert_eq!(way, [[0, 70, 0], [10, 70, 0], [10, 70, 10], [11, 70, 10]]);
        assert!(hub.way([900, 70, 0], [0, 70, 0]).is_empty());
        assert!(facts.island("Nowhere").is_none());
    }

    /// With the real collections, which `out/sky` can have.
    #[test]
    #[ignore = "needs both collections in out/sky, as zips"]
    fn the_real_collections_are_read() {
        let open = |name: &str| std::fs::File::open(format!("../../out/sky/{name}.zip")).unwrap();
        let start = std::time::Instant::now();
        let facts = Facts::read(vec![("neu", open("neu")), ("sh", open("sh"))]).unwrap();
        println!("read in {:?}, {} items", start.elapsed(), facts.items.len());
        let bytes = serde_json::to_vec(&facts).unwrap();
        println!("{} bytes", bytes.len());
        let start = std::time::Instant::now();
        let facts = serde_json::from_slice::<Facts>(&bytes).unwrap().ready();
        println!("loaded in {:?}", start.elapsed());
        assert!(facts.item("HYPERION").unwrap().ways[0].needs.len() == 2);
        assert_eq!(facts.find("Hyperion"), Some("HYPERION"));
        for name in [
            "Hub",
            "Dwarven Mines",
            "Spider's Den",
            "Crimson Isle",
            "Galatea",
            "The Rift",
            "The End",
            "The Park",
            "Jerry's Workshop",
            "The Farming Islands",
            "Crystal Hollows",
            "Gold Mine",
            "Deep Caverns",
            "Dungeon Hub",
            "Backwater Bayou",
        ] {
            assert!(facts.island(name).is_some(), "{name}");
        }
        let hub = facts.island("Hub").unwrap();
        println!("{:?}", hub.way([-3, 70, -70], [91, 76, -4]).len());
    }
}
