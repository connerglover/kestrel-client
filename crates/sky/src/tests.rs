//! Runs plugins as the game would, with the settings from their own files.
use crate::{features, *};
use serde_json::json;
use std::sync::Arc;

pub struct Blocks(pub BTreeMap<Cell, Block>);
impl World for Blocks {
    fn block(&self, at: Cell) -> Block {
        self.0.get(&at).cloned().unwrap_or_default()
    }
}
pub fn block(name: &str) -> Block {
    Block {
        name: name.into(),
        state: String::new(),
    }
}

/// What a plugin's file says about it.
pub fn about(id: &str) -> Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/client");
    let text =
        std::fs::read_to_string(root.join(format!("{id}.rs"))).unwrap_or_else(|_| panic!("{id}"));
    let about = text
        .split("r##\"")
        .nth(1)
        .and_then(|t| t.split("\"##").next())
        .unwrap();
    serde_json::from_str(about).unwrap_or_else(|e| panic!("{id}: {e}"))
}
pub fn defaults(id: &str) -> BTreeMap<String, Value> {
    let about = about(id);
    let all = about["settings"].as_array().unwrap().iter();
    all.map(|s| (s["id"].as_str().unwrap().to_string(), s["default"].clone()))
        .collect()
}

pub struct Try {
    pub sky: Sky,
    pub set: Settings,
    pub world: Blocks,
    _folder: tempfile::TempDir,
}
impl Try {
    pub fn new(ids: &[&str]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        // Lists that are made up keep it from asking the internet.
        let own = folder.path().join("skyblock/made-up");
        std::fs::create_dir_all(&own).unwrap();
        let mut sky = Sky::new(folder.path());
        sky.facts = facts::tests::facts();
        let set: Settings = ids
            .iter()
            .map(|id| (id.to_string(), defaults(id)))
            .collect();
        sky.choose(set.clone(), Vec::new());
        let seen = sky.seen();
        seen.now = 1000.;
        seen.clock = 1.8e9;
        seen.me.name = "Wren".into();
        seen.me.high = 1.62;
        seen.sky.on = 1;
        seen.bag = vec![None; 41];
        Self {
            sky,
            set,
            world: Blocks(BTreeMap::new()),
            _folder: folder,
        }
    }
    pub fn set(&mut self, id: &str, setting: &str, value: Value) -> &mut Self {
        let old = self.set.get_mut(id).unwrap().insert(setting.into(), value);
        assert!(old.is_some(), "{id} has no {setting}");
        self.sky.choose(self.set.clone(), Vec::new());
        self
    }
    pub fn price(&mut self, all: &[(&str, f64)]) {
        for (id, price) in all {
            self.sky.prices.lows.insert(id.to_string(), *price);
            let name = id.replace('_', " ").to_lowercase();
            self.sky.facts.names.insert(name, id.to_string());
        }
    }
    pub fn table(&mut self, name: &str, all: Value) {
        self.sky.facts.tables.insert(name.into(), all);
    }
    pub fn tick(&mut self) -> &mut Self {
        self.sky.seen().now += 0.05;
        self.sky.seen().clock += 0.05;
        self.sky.tick(&self.world);
        self
    }
    pub fn wait(&mut self, seconds: f64) -> &mut Self {
        self.sky.seen().now += seconds;
        self.sky.seen().clock += seconds;
        self.tick()
    }
    pub fn chat(&mut self, text: &str) -> Said {
        let message = Message {
            text: text.into(),
            ..Message::default()
        };
        self.sky.chat(&message, &self.world)
    }
    pub fn hear(&mut self, event: Event) {
        self.sky.hear(&event, &self.world);
    }
    pub fn press(&mut self, slot: Option<usize>, how: How, thing: Option<Thing>) -> bool {
        self.sky.click(&Press { slot, how, thing }, &self.world)
    }
    /// The rows on the HUD as `label: value`.
    pub fn rows(&self, id: &str) -> Vec<String> {
        said(&self.sky.rows(id).map(|r| r[0].clone()).unwrap_or_default())
    }
    pub fn screen(&self, id: &str) -> Vec<String> {
        said(&self.sky.rows(id).map(|r| r[1].clone()).unwrap_or_default())
    }
    pub fn alerts(&mut self) -> Vec<String> {
        self.sky.shown().alerts.drain(..).map(|a| a.text).collect()
    }
    pub fn labels(&mut self) -> Vec<String> {
        let marks = self.sky.shown().marks.iter();
        marks
            .filter_map(|m| match &m.shape {
                Shape::Label(_, text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
    pub fn menu(&mut self, title: &str, size: usize, things: &[(usize, Thing)]) -> &mut Self {
        let mut slots = vec![None; size];
        for (at, thing) in things {
            slots[*at] = Some(Arc::new(thing.clone()));
        }
        self.sky.seen().menu = Some(Menu {
            title: title.into(),
            slots,
        });
        self.tick()
    }
}
fn said(rows: &[Row]) -> Vec<String> {
    let one = |r: &Row| match r {
        Row::Text { label, value, .. } => format!("{label}: {value}"),
        Row::Cells { all, .. } => all.join(" | "),
        Row::Button { name, .. } | Row::Tab { name, .. } | Row::Nothing(name) => name.clone(),
        Row::Spot { name, on, .. } => format!("{name}{}", if *on { ", on" } else { "" }),
        Row::Mark { kind, name, .. } => format!("{kind}: {name}"),
        other => format!("{other:?}"),
    };
    rows.iter().map(one).collect()
}
pub fn thing(name: &str, data: Value, lore: &[&str]) -> Thing {
    let lore = lore.iter().map(|l| l.to_string()).collect();
    Thing {
        kind: "stone".into(),
        name: name.into(),
        data,
        lore,
        count: 1,
        ..Thing::default()
    }
}
pub fn being(id: u32, kind: &str, name: &str, at: seen::Place) -> Being {
    Being {
        id,
        kind: kind.into(),
        name: name.into(),
        at,
        wide: 0.6,
        high: 1.8,
        ..Being::default()
    }
}

/// Every setting that the code asks for is in the plugin's file, and every one in there is
/// asked for somewhere.
#[test]
fn settings_and_code_know_each_other() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut code = BTreeMap::<String, String>::new();
    let mut all = String::new();
    for file in std::fs::read_dir(root.join("src/features"))
        .unwrap()
        .flatten()
    {
        let text = std::fs::read_to_string(file.path()).unwrap();
        let text = text.split("#[cfg(test)]").next().unwrap().to_string();
        // A file can have several plugins, and those before the first belong to all of them.
        let ids: Vec<&str> = text
            .split("fn id(&self) -> &'static str {")
            .skip(1)
            .map(|t| t.split('"').nth(1).unwrap())
            .collect();
        for id in &ids {
            code.insert(id.to_string(), text.clone());
        }
        all += &text;
    }
    all += &std::fs::read_to_string(root.join("src/ctx.rs")).unwrap();
    all += &std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    all += &std::fs::read_to_string(root.join("src/net.rs")).unwrap();
    let ids: Vec<_> = features::all().iter().map(|f| f.id()).collect();
    let mut wrong = Vec::new();
    for id in &ids {
        let settings = defaults(id);
        let text = &code[*id];
        let alone = ids.iter().filter(|i| code[**i] == *text).count() == 1;
        for call in [
            "c.on(\"",
            "c.num(\"",
            "c.word(\"",
            "c.color(\"",
            "c.hit(\"",
            "c.down(\"",
        ] {
            for name in text.split(call).skip(1).filter_map(|t| t.split('"').next()) {
                if alone && !settings.contains_key(name) {
                    wrong.push(format!("{id} has no setting {name}"));
                }
            }
        }
        let own =
            std::fs::read_to_string(root.join(format!("../../plugins/client/{id}.rs"))).unwrap();
        let own = own.split("\"##").last().unwrap().to_uppercase();
        for name in settings.keys() {
            // The theme reads these.
            if ["corner", "rest", "wide"].contains(&name.as_str()) {
                continue;
            }
            if !all.contains(&format!("\"{name}\"")) && !own.contains(&name.to_uppercase()) {
                wrong.push(format!("nothing reads {id}.{name}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn prices_stand_below_items_and_chests() {
    let mut t = Try::new(&["sky_prices"]);
    t.price(&[("SWORD", 2e6), ("RECOMBOBULATOR_3000", 5e6)]);
    let sword = thing("Sword", json!({"id": "SWORD", "rarity_upgrades": 1}), &[]);
    let lines = t.sky.tip(&sword, &Nowhere);
    let of = |l: &str| lines.iter().find(|x| x.label == l).map(|x| x.value.clone());
    assert_eq!(of("Lowest auction").as_deref(), Some("2.00M"));
    assert_eq!(of("With upgrades").as_deref(), Some("7.00M"));
    t.menu("Large Chest", 54, &[(3, sword.clone()), (4, sword.clone())]);
    assert_eq!(t.rows("sky_prices"), ["Worth: 14.00M", "Sword: 14.00M"]);
    let coins = thing("5M coins", json!({}), &[]);
    t.menu("You                  Kit", 45, &[(0, sword), (5, coins)]);
    assert_eq!(t.rows("sky_prices"), ["You give: 7.00M", "You get: 5.00M"]);
}

#[test]
fn the_guard_stops_what_would_hurt() {
    let mut t = Try::new(&["sky_guard"]);
    t.set("sky_guard", "lock", json!(38))
        .set("sky_guard", "bind", json!(48));
    t.sky.seen().over = Some(12);
    t.sky.seen().keys = vec![38];
    t.tick();
    let dirt = || Some(thing("Dirt", json!({"id": "DIRT"}), &[]));
    assert!(t.press(Some(12), How::Left, dirt()), "It is locked.");
    assert!(!t.press(Some(13), How::Left, dirt()));
    t.sky.seen().keys.clear();
    t.tick();
    // Two slots that belong together change places with one click.
    for over in [20, 3] {
        t.sky.seen().over = Some(over);
        t.sky.seen().keys = vec![48];
        t.tick();
        t.sky.seen().keys.clear();
        t.tick();
    }
    assert!(t.press(Some(20), How::Shift, dirt()));
    assert_eq!(t.sky.shown().swap.take(), Some((20, 3)));
    assert!(t.press(Some(3), How::Shift, None));
    assert_eq!(t.sky.shown().swap.take(), Some((20, 3)));
    // Rare things ask once.
    let sword = thing(
        "Sword",
        json!({"id": "SWORD", "rarity_upgrades": 1, "uuid": "a"}),
        &[],
    );
    assert!(t.press(Some(5), How::Drop, Some(sword.clone())));
    assert!(!t.press(Some(5), How::Drop, Some(sword.clone())));
    t.price(&[("SWORD", 1e6)]);
    let buy = thing("Buy Item Right Now", json!({}), &["Price: 9,000,000 coins"]);
    t.menu("BIN Auction View", 54, &[(13, sword), (31, buy.clone())]);
    assert!(t.press(Some(MENU_SLOT + 31), How::Left, Some(buy.clone())));
    assert!(!t.press(Some(MENU_SLOT + 31), How::Left, Some(buy)));
}
const MENU_SLOT: usize = seen::MENU;

#[test]
fn the_chat_gets_quieter() {
    let mut t = Try::new(&["sky_chat"]);
    t.set("sky_chat", "hide", json!("secret word; you got *"));
    t.tick();
    let gone = |t: &mut Try, text: &str| t.chat(text).hidden;
    assert!(gone(&mut t, "Warping..."));
    assert!(gone(&mut t, "You got 3 coins"));
    assert!(gone(&mut t, "[12] Kit: selling my cake /ah kit"));
    assert!(!gone(&mut t, "[12] Kit: hello"));
    assert!(!gone(&mut t, "You found a cave") && gone(&mut t, "You found a cave"));
    assert_eq!(t.chat("Party > [VIP] Kit: hi").color, Some(0x55aaff));
    t.sky.seen().me.at = [0.; 3];
    t.chat("Party > [VIP] Kit: x: 100, y: 70, z: 0");
    t.chat("Party > [VIP] Kit: !ping");
    assert!(t.tick().labels()[0].starts_with("Kit, "));
    assert!(
        t.sky.shown().commands.is_empty(),
        "Nothing is sent by itself."
    );
    t.set("sky_chat", "send", json!(37));
    t.sky.seen().keys = vec![37];
    t.tick();
    assert_eq!(t.sky.shown().commands, ["/pc Ping: 0 ms"]);
}

#[test]
fn a_slayer_boss_is_marked_and_counted() {
    let mut t = Try::new(&["sky_slayer"]);
    t.table(
        "sh/SlayerProfitTrackerItems",
        json!({"slayers": {"Voidgloom Seraph": ["NULL_SPHERE"]}}),
    );
    t.table("sh/Slayer", json!({"spawn_costs": {"VOID": {"4": 50000}}}));
    t.price(&[("NULL_SPHERE", 1000.)]);
    {
        let seen = t.sky.seen();
        seen.sky.slayer = live::Text::new("Voidgloom Seraph");
        (seen.sky.slayer_tier, seen.sky.slayer_state) = (4, 1);
    }
    t.tick();
    t.chat("SLAYER QUEST STARTED!");
    t.sky.seen().sky.slayer_state = 2;
    t.sky.seen().beings = vec![
        being(1, "enderman", "", [0., 64., 0.]),
        being(
            2,
            "armor_stand",
            "☠ Voidgloom Seraph IV 40 Hits",
            [0., 66.5, 0.],
        ),
        being(3, "armor_stand", "Spawned by: Wren", [0., 66.2, 0.]),
    ];
    t.tick();
    assert_eq!(t.alerts(), ["The boss is here"]);
    assert!(
        t.sky
            .shown()
            .marks
            .iter()
            .any(|m| matches!(m.shape, Shape::Around(1, _)))
    );
    assert!(t.rows("sky_slayer").contains(&": 40 hits".to_string()));
    t.hear(Event::Changed {
        at: [3, 64, 0],
        from: block("air"),
        to: block("beacon"),
    });
    assert_eq!(t.alerts(), ["Beacon"]);
    t.sky.seen().bag[0] = Some(Arc::new(thing("Rock", json!({"id": "ROCK"}), &[])));
    t.wait(30.);
    let mut sphere = thing("Null Sphere", json!({"id": "NULL_SPHERE"}), &[]);
    sphere.count = 70;
    t.sky.seen().bag[1] = Some(Arc::new(sphere));
    t.tick();
    t.sky.seen().sky.slayer_state = 3;
    t.tick();
    let rows = t.rows("sky_slayer");
    assert!(
        rows.contains(&"Null Sphere: 70 (70.0k)".to_string()),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.starts_with("Best: 30."))
            && rows.contains(&"Profit: 20.0k".to_string()),
        "{rows:?}"
    );
}

#[test]
fn a_run_has_its_parts_and_puzzles() {
    let mut t = Try::new(&["sky_dungeon"]);
    t.sky.seen().sky.floor = live::Text::new("F7");
    t.sky.seen().tab = [
        "Party (2)",
        "[312] Wren (Mage XXXIV)",
        "[45] Kit (Mage I)",
        "",
        "Puzzles: (2)",
        " Quiz: [✔] (Wren)",
        " ???: [✦]",
        "",
    ]
    .map(String::from)
    .to_vec();
    t.tick();
    assert_eq!(t.alerts(), ["Two players are Mage"]);
    t.chat("[NPC] Mort: Here, I found this map when I first entered the dungeon.");
    t.wait(60.);
    t.chat("The BLOOD DOOR has been opened!");
    t.wait(100.);
    t.chat("[BOSS] Maxor: WELL! WELL! WELL! LOOK WHO'S HERE!");
    let rows = t.tick().rows("sky_dungeon");
    for row in [
        "Quiz: Done",
        "???: Open",
        "Mimic: Alive",
        "Blood open: 1:01 (1:01)",
        "Boss entry: 1:41 (2:41)",
    ] {
        assert!(rows.contains(&row.to_string()), "{row} {rows:?}");
    }
}
