//! The Crimson Isle: today's quests, the dojo, and what else happens there.
use super::pre::*;

#[derive(Default)]
pub struct Crimson {
    /// Wool in the dojo that will turn red: which, and since when.
    wool: Vec<(Cell, f64)>,
    volcano: String,
    /// Which way to a hostage was chosen: the faction and how hard it is.
    rescue: Option<String>,
    flower: String,
}
/// What the zombies in the test of discipline wear, and what to hit them with.
const HELMETS: [(&str, &str); 4] = [
    ("leather_helmet", "wooden_sword"),
    ("golden_helmet", "golden_sword"),
    ("iron_helmet", "iron_sword"),
    ("diamond_helmet", "diamond_sword"),
];

/// Quests of today that are not done: the name, and how many.
fn quests(c: &Ctx) -> Vec<(String, f64)> {
    let one = |l: &str| {
        let l = l.strip_prefix('✖')?.trim();
        Some(match l.rsplit_once(" x") {
            Some((name, n)) if text::num(n).is_some() => (name.to_string(), text::num(n)?),
            _ => (l.to_string(), 1.),
        })
    };
    c.seen.part("Faction Quests:").filter_map(one).collect()
}
impl Crimson {
    fn dojo(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let test = seen.line("Challenge: ");
        let held = seen.held().map_or("", |t| &*t.kind);
        for b in &seen.beings {
            if test.contains("Discipline") && b.kind == "zombie" {
                let hat = b
                    .gear
                    .iter()
                    .find_map(|t| HELMETS.iter().find(|h| h.0 == t.kind));
                if let Some(hat) = hat {
                    c.around(b, if hat.1 == held { GOOD } else { BAD });
                }
            } else if test.contains("Force") && b.kind == "armor_stand" {
                // A creature with less than nothing takes points away.
                if let Some(mob) = seen
                    .under(b)
                    .filter(|_| b.name.contains('-') || b.name.contains('+'))
                {
                    c.around(mob, if b.name.contains('-') { BAD } else { GOOD });
                }
            }
        }
        if !test.contains("Mastery") {
            self.wool.clear();
        }
        for (i, (at, since)) in self.wool.clone().into_iter().enumerate() {
            // It takes seven seconds from yellow to red.
            c.label(
                middle(at),
                format!("{:.1}", (7. - (c.now - since)).max(0.)),
                if i == 0 { GOOD } else { WARN },
            );
        }
        self.wool.retain(|w| c.now - w.1 < 9.);
    }
}
impl Feature for Crimson {
    fn id(&self) -> &'static str {
        "sky_crimson"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        if seen.island() != "Crimson Isle" {
            return;
        }
        if c.on("dojo") && seen.area().contains("Dojo") {
            self.dojo(c);
        }
        if c.on("pearls") && seen.area().contains("Belly of the Beast") {
            for b in seen.beings.iter().filter(|b| {
                b.kind == "armor_stand" && b.gear.iter().any(|t| t.kind == "player_head")
            }) {
                c.around(b, PURPLE);
                c.label(b.middle(), "Pearl", PURPLE);
            }
        }
        let volcano = seen.line("Volcano:").to_string();
        if c.on("volcano")
            && !self.volcano.is_empty()
            && !volcano.is_empty()
            && volcano != self.volcano
        {
            c.alert(format!("Volcano: {}", volcano.to_lowercase()), WARN);
        }
        self.volcano = volcano;
        if c.on("places") {
            let table = c.facts.table("sh/CrimsonIsleReputation").as_object();
            for (name, _) in quests(c) {
                let one = table.into_iter().flatten().find_map(|(_, all)| {
                    all.as_object()?
                        .iter()
                        .find(|q| name.contains(q.0.as_str()))
                });
                let at = one
                    .and_then(|q| q.1["location"].as_array())
                    .filter(|a| a.len() == 3);
                if let Some(at) = at {
                    let at = [0, 1, 2].map(|i| at[i].as_f64().unwrap_or(0.).floor() as i32);
                    c.label(
                        [
                            f64::from(at[0]) + 0.5,
                            f64::from(at[1]) + 2.,
                            f64::from(at[2]) + 0.5,
                        ],
                        &name,
                        WARN,
                    );
                }
            }
        }
        if let Some(way) = self.rescue.clone().filter(|_| c.on("rescue")) {
            let faction = if seen.tab.iter().any(|l| l.contains("Mage Reputation")) {
                "barb"
            } else {
                "mage"
            };
            let all = &c.facts.table("sh/RescueMissionWaypoints")[faction];
            // The hardest one has two ways, so the one that begins closer.
            let ways = [way.clone(), format!("{way}1"), format!("{way}2")];
            let ways = ways.iter().filter_map(|w| {
                Some(
                    all[w]
                        .as_array()?
                        .iter()
                        .filter_map(|p| place(p.as_str()?))
                        .collect::<Vec<Cell>>(),
                )
            });
            let near = |w: &Vec<Cell>| {
                w.iter()
                    .map(|p| far(middle(*p), seen.me.at))
                    .fold(f64::INFINITY, f64::min)
            };
            if let Some(way) = ways.min_by(|a, b| near(a).total_cmp(&near(b))) {
                c.route(&way, 8);
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Changed { at, to, .. } = event
            && c.seen.area().contains("Dojo")
        {
            if to.is("yellow_wool") {
                self.wool.push((*at, c.now));
            } else if to.is("red_wool") || to.none() {
                self.wool.retain(|w| w.0 != *at);
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text == "A Vanquisher is spawning nearby!" && c.on("vanquisher") {
            c.times("Vanquishers");
            c.alert("Vanquisher", PURPLE);
        }
        if let Some(l) = like(text, "BEWARE - * Is Spawning.").filter(|_| c.on("vanquisher")) {
            c.alert(format!("{} comes", l[0]), WARN);
        }
        if text.starts_with("[NPC] Pablo: ") {
            let name = [
                "Enchanted Poppy",
                "Enchanted Dandelion",
                "Enchanted Red Mushroom",
                "Enchanted Lily Pad",
                "Doublegrass",
                "Vermilion Bloom",
                "Cavern Lily",
            ];
            let table = &c.facts.names;
            let known = text
                .split_once(" an ")
                .or(text.split_once(" a "))
                .map(|t| t.1.trim_end_matches([' ', '.', '!', '?']));
            let flower = name
                .iter()
                .find(|n| text.contains(**n))
                .map(|n| n.to_string());
            let flower = flower.or_else(|| {
                known
                    .map(|k| k.trim_end_matches(" today").to_string())
                    .filter(|k| table.contains_key(&k.to_lowercase()))
            });
            if let Some(flower) = flower {
                self.flower = flower;
            }
        }
        if text.starts_with("The guards captured you")
            || text.starts_with("You left the area and failed your rescue")
            || text.contains("You completed your rescue quest")
        {
            self.rescue = None;
        }
    }
    fn menu(&mut self, _: &mut Ctx, menu: &Menu) {
        if let Some(l) = menu
            .all()
            .find_map(|(_, t)| like(&t.name, "* Rescue Mission"))
        {
            self.rescue = Some(l[0].trim().into());
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.seen.island() != "Crimson Isle" {
            return;
        }
        if c.on("quests") {
            let table = c.facts.table("sh/CrimsonIsleReputation");
            for (name, n) in quests(c) {
                let item = table["FETCH"][&name]["item"]
                    .as_str()
                    .or(table["FISHING"][&name]["item"].as_str());
                match item {
                    Some(id) => {
                        let have = c.owned(id) as f64;
                        tinted(
                            out,
                            if have >= n { GOOD_ROW } else { None },
                            &name,
                            format!("{have:.0}/{n:.0}"),
                        );
                    }
                    None => row(
                        out,
                        &name,
                        if n > 1. {
                            format!("{n:.0} times")
                        } else {
                            String::new()
                        },
                    ),
                }
            }
            if !self.flower.is_empty() {
                row(out, "Pablo wants", &self.flower);
            }
        }
        if c.on("volcano") && !self.volcano.is_empty() {
            row(out, "Volcano", text::title(&self.volcano.to_lowercase()));
        }
        if c.on("reputation") {
            let line = c.seen.tab.iter().position(|l| l.contains(" Reputation:"));
            if let Some(n) = line
                .and_then(|i| c.seen.tab.get(i + 1))
                .and_then(|l| text::num(l.trim()))
            {
                row(out, "Reputation", long(n));
            }
        }
    }
}
