//! Bosses and other fights outside of slayer quests and dungeons.
use super::pre::*;

#[derive(Default)]
pub struct Bosses {
    /// Health of the boss that is closest, over the last seconds.
    past: Vec<(f64, f64)>,
    boss: String,
    /// What the player hit last, and when.
    hit: BTreeMap<u32, f64>,
    /// Eyes the player placed, and how it went with the dragon.
    eyes: i32,
    dragon: String,
    weight: Option<f64>,
    mother: String,
    guard: String,
    combo: i64,
    /// Which bosses come back, and when.
    back: Vec<(&'static str, f64)>,
}
/// Bosses with a name above them.
const NAMES: &[&str] = &[
    "Arachne",
    "Broodmother",
    "Endstone Protector",
    "Bladesoul",
    "Mage Outlaw",
    "Barbarian Duke X",
    "Ashfang",
    "Magma Boss",
    "Headless Horseman",
    "Bal",
    "Boss Corleone",
    "Lord Jawbus",
    "Thunder",
    "Kuudra",
    "Vanquisher",
];
const NETHER: &[&str] = &[
    "Bladesoul",
    "Mage Outlaw",
    "Barbarian Duke X",
    "Ashfang",
    "Magma Boss",
];

/// What a place in the fight is worth, and what everyone gets from the damage and the eyes.
fn weight(place: f64, damage: f64, first: f64, eyes: i32) -> f64 {
    let place = match place as i32 {
        1 => 200.,
        2 => 175.,
        3 => 150.,
        4 => 125.,
        5 => 110.,
        6..=8 => 100.,
        9..=10 => 90.,
        11..=12 => 80.,
        _ => 70.,
    };
    let part = if first > 0. {
        (damage / first).min(1.) * 100.
    } else {
        0.
    };
    place + part + f64::from(eyes.min(4)) * 100.
}
impl Feature for Bosses {
    fn id(&self) -> &'static str {
        "sky_bosses"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        self.hit.retain(|_, at| c.now - *at < 20.);
        self.back.retain(|b| b.1 > c.now);
        let here = seen
            .beings
            .iter()
            .filter(|b| b.kind == "armor_stand" && b.name.ends_with('❤'));
        let boss = here
            .filter_map(|b| Some((NAMES.iter().find(|n| b.name.contains(**n))?, b)))
            .min_by(|a, b| far(a.1.at, seen.me.at).total_cmp(&far(b.1.at, seen.me.at)));
        let mut health = boss.and_then(|(name, b)| {
            let text = b.name.rsplit(' ').next()?;
            Some((name.to_string(), text::num(text)?, b))
        });
        if let Some((_, _, b)) = &health
            && let Some(mob) = seen.under(b)
            && c.on("mark")
        {
            c.around(mob, WARN);
        }
        let hp = text::num(seen.line("Dragon HP:"));
        let now = health
            .take()
            .map(|h| (h.0, h.1))
            .or(hp.map(|h| ("Dragon".into(), h)));
        match now {
            Some((name, health)) => {
                if name != self.boss {
                    self.past.clear();
                    self.boss = name;
                }
                self.past.push((c.now, health));
                self.past.retain(|p| c.now - p.0 < 5.);
            }
            None if self.past.last().is_none_or(|p| c.now - p.0 > 3.) => {
                self.past.clear();
                self.boss.clear();
            }
            None => {}
        }
        let mother = seen.line("Broodmother:").to_string();
        if mother != self.mother && ["Imminent", "Alive!"].contains(&&*mother) && c.on("spiders") {
            c.alert(format!("Broodmother: {}", mother.to_lowercase()), WARN);
        }
        self.mother = mother;
        let guard = seen.line("Protector:").to_string();
        if guard != self.guard
            && ["Summoned", "Awakening"].iter().any(|s| guard.contains(s))
            && c.on("end")
        {
            c.alert(
                format!("Endstone Protector: {}", guard.to_lowercase()),
                WARN,
            );
        }
        self.guard = guard;
        if c.on("end") {
            for b in &seen.beings {
                // A special Zealot carries the frame of a portal.
                if b.kind == "enderman" && b.gear.iter().any(|t| t.kind == "end_portal_frame") {
                    c.around(b, PURPLE);
                    c.label(b.middle(), "Special", PURPLE);
                }
            }
        }
        if c.on("ashfang") && self.boss == "Ashfang" {
            for b in seen.beings.iter().filter(|b| b.kind == "armor_stand") {
                if b.name.contains("Blazing Soul") {
                    c.label(b.middle(), "Soul", WARN);
                } else if let Some(color) =
                    [("Acolyte", BLUE), ("Follower", GRAY), ("Underling", BAD)]
                        .iter()
                        .find(|k| b.name.contains(k.0))
                        .map(|k| k.1)
                    && let Some(mob) = seen.under(b)
                {
                    c.around(mob, color);
                }
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        match event {
            Event::Attack {
                being: Some(id), ..
            } => _ = self.hit.insert(*id, c.now),
            Event::Gone(id) => {
                if self.hit.remove(id).is_some() && c.seen.area().contains("Dragon's Nest") {
                    c.times("Zealots");
                    let n = c.kept()["zealots"].as_i64().unwrap_or(0) + 1;
                    c.kept_map().insert("zealots".into(), n.into());
                }
            }
            Event::Gained(id, n) => {
                let table = c.facts.table("sh/GhostDrops");
                let ghost = ["ghost_drops", "sacks_drops"].iter().any(|t| {
                    table[t]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|d| d == id))
                });
                if c.seen.area().contains("The Mist") && ghost {
                    c.count(id, *n);
                }
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("[BOSS] Arachne: ") && c.on("spiders") && c.once("arachne", 60.) {
            c.alert("Arachne", WARN);
        }
        if is(text, "☄ * placed an Arachne*") && c.on("spiders") {
            c.alert_every(10., "Arachne comes", WARN);
        }
        if text.starts_with("A special Zealot has spawned nearby!") {
            c.kept_map().insert("zealots".into(), 0.into());
            if c.on("end") {
                c.alert("Special Zealot", PURPLE);
            }
        }
        if text.starts_with("☬ You placed a Summoning Eye!") {
            self.eyes += 1;
        } else if text == "You recovered a Summoning Eye!" {
            self.eyes -= 1;
        }
        if let Some(l) = like(text, "☬ The * Dragon has spawned!") {
            self.dragon = l[0].into();
            if c.on("end") {
                c.alert(format!("{} Dragon", l[0]), PURPLE);
            }
        }
        if text.contains("Damager - ")
            && text.contains("1st")
            && let Some(first) = text.rsplit(" - ").next().and_then(text::num)
        {
            self.weight = Some(-first);
        }
        if let Some(l) = like(text, "Your Damage: * (Position #*)") {
            let damage = text::num(l[0]).unwrap_or(0.);
            let place = text::num(l[1]).unwrap_or(99.);
            if !self.dragon.is_empty() {
                let first = self.weight.map_or(damage, |w| -w);
                self.weight = Some(weight(place, damage, first, self.eyes));
                self.eyes = 0;
                if c.on("weight") {
                    let w = self.weight.unwrap_or(0.);
                    let table = c.facts.table("sh/DragonProfitTrackerItems")["items"].as_object();
                    let can = |id: &str| {
                        table.is_some_and(|t| {
                            t.get(id)
                                .and_then(|i| i["weight"].as_f64())
                                .is_some_and(|n| w >= n)
                        })
                    };
                    let kind = self.dragon.to_uppercase();
                    let more = if can("ENDER_DRAGON;4") {
                        "enough for the pet"
                    } else if can(&format!("{kind}_DRAGON_CHESTPLATE")) {
                        "enough for a chestplate"
                    } else {
                        "not enough for a chestplate"
                    };
                    c.say(format!("Dragon weight: {w:.0}, {more}."));
                }
                self.dragon.clear();
            }
        }
        if let Some(l) = like(text, "* DOWN!")
            && let Some(name) = NETHER.iter().find(|n| n.eq_ignore_ascii_case(l[0].trim()))
        {
            self.back.retain(|b| b.0 != *name);
            self.back.push((name, c.now + 120.));
            c.times(name);
        }
        if text.contains("Cryogenic Blast hit you") && c.on("ashfang") {
            c.alert_every(3., "Frozen", BLUE);
        }
        if let Some(l) = like(
            text,
            "Your Kill Combo has expired! You reached a * Kill Combo!",
        ) {
            self.combo = 0;
            c.say(format!("Kill combo: {}", l[0]));
        } else if let Some(l) = like(text, "+* Kill Combo*") {
            self.combo = text::num(l[0]).unwrap_or(0.) as i64;
        }
        if text.contains("materialized 1,000,000 coins") {
            c.coins(1e6);
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if !menu.title.contains("Bestiary") || !c.on("bestiary") {
            return;
        }
        for (i, t) in menu.all() {
            if let Some(l) = t
                .lore
                .iter()
                .find_map(|l| like(l.trim(), "Progress to Tier *: *%"))
            {
                let slot = c.slot(MENU + i);
                slot.low = format!("{:.0}%", text::num(l[1]).unwrap_or(0.));
            } else if t.has("(MAX!)") {
                c.slot(MENU + i).low = "Max".into();
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if let (Some(first), Some(last)) = (self.past.first(), self.past.last()) {
            if c.on("health") {
                row(out, &self.boss, short(last.1));
            }
            let took = last.0 - first.0;
            if c.on("damage") && took > 1. && first.1 > last.1 {
                row(out, "Damage in a second", short((first.1 - last.1) / took));
            }
        }
        if c.seen.area().contains("Dragon's Nest") && c.on("end") {
            let n = c.kept()["zealots"].as_i64().unwrap_or(0);
            row(out, "Zealots since a special one", long(n as f64));
            row(out, "Eyes you placed", self.eyes);
        }
        if c.on("nether") {
            for (name, at) in &self.back {
                row(out, name, span(at - c.now));
            }
        }
        if c.seen.area().contains("The Mist") && c.on("ghosts") {
            if self.combo > 0 {
                row(out, "Kill combo", self.combo);
            }
            c.tally_rows(out);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        c.tally_screen(out);
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        c.tally_press(button);
    }
}
