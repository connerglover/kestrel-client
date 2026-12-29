//! The slayer quest: the boss and what it does, how long it takes, and what it leaves.
use super::pre::*;

#[derive(Default)]
pub struct Slayer {
    /// The quest that runs, its state and when it changed.
    state: i32,
    since: f64,
    quest: f64,
    boss: Option<u32>,
    /// How long the last one took to come, and to go.
    came: f64,
    took: f64,
    /// Beacons of a Voidgloom, and when they go off.
    beacons: Vec<(Cell, f64)>,
    /// What stands above the boss now.
    lines: Vec<(String, Option<i32>)>,
    /// When something the boss does ends.
    until: Option<(&'static str, f64)>,
    meter: Option<f64>,
}
const MINIS: &[&str] = &[
    "Revenant Sycophant",
    "Revenant Champion",
    "Deformed Revenant",
    "Atoned Champion",
    "Atoned Revenant",
    "Tarantula Vermin",
    "Tarantula Beast",
    "Mutant Tarantula",
    "Primordial Jockey",
    "Primordial Viscount",
    "Pack Enforcer",
    "Sven Follower",
    "Sven Alpha",
    "Voidling Devotee",
    "Voidling Radical",
    "Voidcrazed Maniac",
    "Flare Demon",
    "Kindleheart Demon",
    "Burningsoul Demon",
];
/// The boss's shield, its color, and what the dagger for it is made of.
const SHIELDS: &[(&str, u32, &[&str])] = &[
    ("ASHEN", 0x555555, &["stone_sword"]),
    ("SPIRIT", 0xffffff, &["iron_sword"]),
    ("AURIC", 0xffff55, &["golden_sword"]),
    ("CRYSTAL", 0x55ffff, &["diamond_sword"]),
];
/// The head of a Nukekubi.
const HEAD: &str = "eb07594e2df273921a77c101d0bfdfa1115abed5b9b2029eb496ceba9bdbb4b3";
/// Quests, the word for them in the lists, and creatures that belong to them.
const QUESTS: &[(&str, &str, &[&str])] = &[
    ("Revenant Horror", "REVENANT", &["Zombie", "Ghoul"]),
    (
        "Tarantula Broodfather",
        "TARANTULA",
        &["Spider", "Broodfather"],
    ),
    ("Sven Packmaster", "SVEN", &["Wolf", "Spirit", "Howling"]),
    (
        "Voidgloom Seraph",
        "VOID",
        &["Enderman", "Zealot", "Voidling"],
    ),
    ("Inferno Demonlord", "INFERNO", &["Blaze", "Bezal"]),
    (
        "Riftstalker Bloodfiend",
        "VAMPIRE",
        &["Vampire", "Bloodfiend"],
    ),
];
/// Whether a picture of a head is this one.
pub fn shows(skin: &str, id: &str) -> bool {
    crate::prices::unletter(skin)
        .is_some_and(|all| all.windows(id.len()).any(|w| w == id.as_bytes()))
}
impl Slayer {
    fn boss(&mut self, c: &mut Ctx, being: &Being) {
        let seen = c.seen;
        let near = |b: &&Being| b.kind == "armor_stand" && far(b.at, being.at) < 5.;
        let names: Vec<&Being> = seen
            .beings
            .iter()
            .filter(near)
            .filter(|b| !b.name.is_empty())
            .collect();
        let name = &*seen.sky.slayer.str().to_string();
        if c.on("boss") {
            c.around(being, c.color("tint"));
        }
        for stand in &names {
            let text = &*stand.name;
            if text.contains('❤') || text.contains(" Hits") {
                if let Some(l) = like(text, "* Hits") {
                    let n = l[0].rsplit(' ').next().unwrap_or("");
                    self.lines.push((format!("{n} hits"), WARN_ROW));
                } else if let Some(health) = text.split(' ').find(|w| w.ends_with('❤')) {
                    let tint = text.contains('҉').then_some(kestrel_plugins::live::GOOD);
                    self.lines.push((health.into(), tint));
                    if text.contains('҉') && c.on("steak") {
                        c.alert_every(10., "Use the steak now", GOOD);
                    }
                }
            }
            if text.contains("TWINCLAWS") && c.on("claws") {
                c.alert_every(3., "Twinclaws", BAD);
                self.lines.push((text.trim().into(), BAD_ROW));
            }
            if let Some((shield, color, _)) = SHIELDS.iter().find(|s| text.starts_with(s.0)) {
                if c.on("shield") {
                    c.around(being, *color);
                    self.lines.push((text::title(shield), None));
                    let attuned = c.seen.held().map(|t| t.kind.clone()).unwrap_or_default();
                    let known = SHIELDS.iter().any(|s| s.2.contains(&&*attuned));
                    let right = SHIELDS
                        .iter()
                        .any(|s| s.0 == *shield && s.2.contains(&&*attuned));
                    if known && !right {
                        self.lines.push(("Other dagger".into(), BAD_ROW));
                    }
                }
            }
        }
        if name.starts_with("Voidgloom") && c.on("laser") {
            // It sits on something that nobody sees while the laser is there.
            let sits = seen.beings.iter().any(|b| {
                b.kind == "armor_stand"
                    && b.name.is_empty()
                    && b.unseen
                    && far(b.at, being.at) < 0.6
                    && being.at[1] - b.at[1] > 0.4
            });
            match self.until {
                None if sits => self.until = Some(("Laser", c.now + 8.2)),
                Some(("Laser", _)) if !sits => self.until = None,
                _ => {}
            }
        }
        if name.starts_with("Revenant") && c.on("boom") {
            let tnt = seen
                .beings
                .iter()
                .find(|b| b.kind == "tnt" && far(b.at, being.at) < 12.);
            if let Some(tnt) = tnt {
                c.mark(Shape::Ring(tnt.at, 6.), BAD, false);
                c.alert_every(4., "It explodes", BAD);
            }
        }
        if c.on("heads") {
            for b in seen
                .beings
                .iter()
                .filter(|b| b.kind == "armor_stand" && far(b.at, being.at) < 25.)
            {
                if b.gear
                    .iter()
                    .any(|t| !t.skin.is_empty() && shows(&t.skin, HEAD))
                {
                    c.around(b, PURPLE);
                    c.mark(
                        Shape::Pointer([b.at[0], b.at[1] + 1.7, b.at[2]]),
                        PURPLE,
                        false,
                    );
                }
            }
        }
    }
    fn best(c: &mut Ctx, took: f64) {
        let key = format!(
            "{} {}",
            c.seen.sky.slayer.str(),
            text::roman(c.seen.sky.slayer_tier)
        );
        let best = c.kept()["best"][&key].as_f64();
        if best.is_none_or(|b| took < b) {
            if best.is_some() && c.on("record") {
                c.alert(format!("New best time: {took:.1} s"), GOOD);
            }
            if !c.kept()["best"].is_object() {
                c.kept()["best"] = json!({});
            }
            c.kept()["best"][key] = took.into();
        }
    }
}
impl Feature for Slayer {
    fn id(&self) -> &'static str {
        "sky_slayer"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let s = &seen.sky;
        self.lines.clear();
        if s.slayer_state != self.state {
            match (self.state, s.slayer_state) {
                (_, 1) => self.quest = c.now,
                (_, 2) => {
                    self.came = c.now - self.quest;
                    if c.on("spawned") {
                        c.alert("The boss is here", BAD);
                    }
                }
                (2, 3) => {
                    self.took = c.now - self.since;
                    Self::best(c, self.took);
                    c.times(&format!(
                        "{} {}",
                        s.slayer.str(),
                        text::roman(s.slayer_tier)
                    ));
                }
                _ => {}
            }
            (self.state, self.since) = (s.slayer_state, c.now);
        }
        if c.on("minis") {
            for b in &seen.beings {
                if MINIS.iter().any(|m| b.name.contains(m))
                    && let Some(mini) = seen.under(b)
                {
                    c.around(mini, c.color("mini_tint"));
                    if c.on("mini_alert") && far(mini.at, seen.me.at) < 20. {
                        c.alert_every(15., "Miniboss", WARN);
                    }
                }
            }
        }
        // Its owner stands below the name of a boss.
        let own = format!("Spawned by: {}", seen.me.name);
        let boss = seen
            .beings
            .iter()
            .find(|b| b.name == own)
            .and_then(|b| seen.under(b));
        let old = self
            .boss
            .and_then(|id| seen.being(id))
            .filter(|_| self.state == 2);
        self.boss = boss.or(old).map(|b| b.id);
        if let Some(being) = boss.or(old) {
            self.boss(c, being);
        } else {
            self.until = None;
        }
        self.beacons.retain(|b| c.now < b.1);
        for (at, until) in &self.beacons {
            c.place(*at, &format!("{:.1} s", until - c.now), BAD);
        }
        if c.on("pillars") {
            for b in &seen.beings {
                if let Some(l) = like(&b.name, "*s * hits") {
                    c.label(b.at, format!("{} s", l[0]), BAD);
                    c.cube(cell(b.at), WARN, false);
                    if far(b.at, seen.me.at) < 12. {
                        c.alert_every(6., "Fire pillar", WARN);
                    }
                }
            }
        }
        if c.on("eggs") {
            for b in &seen.beings {
                if like(&b.name, "*s */*").is_some_and(|l| l[0].parse::<f64>().is_ok()) {
                    let [x, y, z] = b.at;
                    c.label([x, y + 0.6, z], &*b.name, WARN);
                    c.cube(cell(b.at), WARN, false);
                }
            }
        }
        if c.on("pups") && self.state == 2 && s.slayer.str().starts_with("Sven") {
            for b in &seen.beings {
                let kin = [
                    "Packmaster Soul",
                    "Follower Soul",
                    "Primal Soul",
                    "Warrior Wolf",
                    "Ranger Wolf",
                    "Howling Wolf",
                    "Explosive Wolf",
                ];
                if kin.iter().any(|k| b.name.contains(k))
                    && let Some(wolf) = seen.under(b)
                {
                    let color = if b.name.contains("Explosive") {
                        BAD
                    } else {
                        BLUE
                    };
                    c.around(wolf, color);
                }
            }
        }
        if c.on("effigies") && seen.area() == "Stillgore Château" {
            let all = c.facts.table("sh/RiftEffigies")["locations"].as_array();
            for at in all.into_iter().flatten().filter_map(|p| place(p.as_str()?)) {
                if far(middle(at), seen.me.at) < 60. {
                    c.place(at, "Effigy", PURPLE);
                }
            }
        }
        // Close to the boss, so that nobody is surprised.
        if s.slayer_state == 1 && s.slayer_need > 0 {
            let part = f64::from(s.slayer_have) / f64::from(s.slayer_need) * 100.;
            let least = c.num("soon");
            if least > 0. && part >= least && c.once("soon", 120.) {
                c.alert(format!("The boss comes soon: {part:.0}%"), WARN);
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        let seen = c.seen;
        match event {
            Event::Changed { at, to, .. } if to.name == "beacon" && c.on("beacon") => {
                let boss = self.boss.and_then(|id| seen.being(id));
                if boss.is_some_and(|b| far(b.at, middle(*at)) < 20.) {
                    self.beacons.push((*at, c.now + 5.));
                    c.alert("Beacon", BAD);
                }
            }
            Event::Changed { at, from, .. } if from.name == "beacon" => {
                self.beacons.retain(|b| b.0 != *at);
            }
            Event::Attack {
                being: Some(id), ..
            } if c.on("wrong") => {
                let quest = QUESTS.iter().find(|q| q.0 == seen.sky.slayer.str());
                let Some((quest, being)) = quest.zip(seen.being(*id)) else {
                    return;
                };
                if seen.sky.slayer_state != 1 {
                    return;
                }
                let name = seen
                    .beings
                    .iter()
                    .filter(|b| b.name.starts_with("[Lv") && far(b.at, being.at) < 3.5)
                    .find(|b| seen.under(b).is_some_and(|u| u.id == *id));
                let Some(name) = name.map(|b| &*b.name) else {
                    return;
                };
                let other = QUESTS.iter().find(|q| q.2.iter().any(|w| name.contains(w)));
                if other.is_some_and(|o| o.0 != quest.0) {
                    let text = format!("Your quest is {}", quest.0);
                    c.alert_every(60., &text, BAD);
                }
            }
            Event::Gained(id, n) if seen.sky.slayer_state != 0 => {
                let all = &c.facts.table("sh/SlayerProfitTrackerItems")["slayers"];
                let list = all[seen.sky.slayer.str()].as_array();
                if list.is_some_and(|l| l.iter().any(|i| i == &**id)) {
                    c.count(id, *n);
                    let worth = c.worth(id).unwrap_or(0.);
                    let least = c.num("dear") * 1e6;
                    if least > 0. && worth >= least {
                        let text = format!("{} ({})", c.name(id), short(worth));
                        c.alert_with(text, PURPLE, "entity.player.levelup");
                    }
                }
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text == "SLAYER QUEST STARTED!" {
            let s = &c.seen.sky;
            let quest = QUESTS
                .iter()
                .find(|q| q.0 == s.slayer.str())
                .map_or("", |q| q.1);
            let costs = &c.facts.table("sh/Slayer")["spawn_costs"][quest];
            let tier = (s.slayer_tier - 1).max(0) as usize;
            let cost = costs[tier]
                .as_f64()
                .or_else(|| costs[(tier + 1).to_string()].as_f64());
            c.coins(-cost.unwrap_or(0.));
        } else if text.starts_with("YOU COCOONED YOUR SLAYER BOSS") && c.on("cocoon") {
            c.alert("Cocooned", PURPLE);
        } else if let Some(l) = like(text, "RNG Meter - * Stored XP") {
            self.meter = text::num(l[0]);
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.seen.sky.slayer_state == 0 {
            if c.on("profit_after") && !c.keep.tally_of("sky_slayer", false).empty() {
                c.tally_rows(out);
            }
            return;
        }
        if c.on("health") {
            for (text, tint) in &self.lines {
                tinted(out, *tint, "", text);
            }
        }
        if let Some((what, end)) = self.until {
            tinted(
                out,
                BAD_ROW,
                what,
                format!("{:.1} s", (end - c.now).max(0.)),
            );
        }
        if c.on("came") && self.came > 0. {
            row(out, "Came after", format!("{:.0} s", self.came));
        }
        if c.on("best") {
            let s = &c.seen.sky;
            let key = format!("{} {}", s.slayer.str(), text::roman(s.slayer_tier));
            if let Some(best) = c.kept()["best"][&key].as_f64() {
                row(out, "Best", format!("{best:.1} s"));
            }
        }
        if c.on("meter")
            && let Some(n) = self.meter
        {
            row(out, "RNG meter", short(n));
        }
        if c.on("profit") {
            c.tally_rows(out);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        c.tally_screen(out);
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        c.tally_press(button);
    }
    fn arrived(&mut self, _: &mut Ctx) {
        (self.boss, self.until) = (None, None);
        self.beacons.clear();
    }
}
