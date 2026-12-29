//! Fishing: the bite, sea creatures, trophies and what all of it is worth.
use super::pre::*;

#[derive(Default)]
pub struct Fishing {
    /// When the hook was in the water last.
    last: f64,
    double: bool,
    /// The player's own sea creatures that are still alive: the first one's time.
    first: Option<f64>,
    bait: Option<(String, i64)>,
    bites: bool,
    golden: f64,
}
/// The creature that this message announces, and what the collections say about it.
fn caught<'a>(c: &'a Ctx, text: &str) -> Option<(&'a str, &'a Value)> {
    let all = c.facts.table("sh/SeaCreatures").as_object()?.values();
    { all.filter_map(|v| v["sea_creatures"].as_object()).flatten() }
        .find(|(_, one)| one["chat_message"] == text)
        .map(|(name, one)| (name.as_str(), one))
}
/// Which list of things to count someone's catch with.
fn fished(c: &Ctx, id: &str) -> bool {
    let all = c.facts.table("sh/FishingProfitItems")["categories"].as_object();
    all.into_iter()
        .flatten()
        .any(|(_, l)| l.as_array().is_some_and(|l| l.iter().any(|i| i == id)))
}
fn trophies(c: &Ctx) -> bool {
    c.seen.island() == "Crimson Isle"
}
impl Feature for Fishing {
    fn id(&self) -> &'static str {
        "sky_fishing"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        *self = Self::default();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let bobber = seen
            .beings
            .iter()
            .find(|b| b.kind == "fishing_bobber" && b.name == seen.me.name);
        let mut bites = false;
        if let Some(bobber) = bobber {
            self.last = c.now;
            // The time stands above the hook, and three signs once something bites.
            let sign = seen.beings.iter().find(|b| {
                b.kind == "armor_stand"
                    && far(b.at, bobber.at) < 3.
                    && (b.name == "!!!" || b.name.parse::<f64>().is_ok())
            });
            if let Some(sign) = sign {
                bites = sign.name == "!!!";
                if c.on("hook") {
                    let [x, y, z] = bobber.at;
                    c.label([x, y + 1., z], &*sign.name, if bites { BAD } else { WHITE });
                }
            }
        }
        if bites && !self.bites && c.on("bite") {
            c.alert_with("", WHITE, "block.note_block.pling");
        }
        self.bites = bites;
        let mine = seen
            .beings
            .iter()
            .filter(|b| b.kind == "armor_stand" && far(b.at, seen.me.at) < 40.);
        let mut alive = 0;
        for b in mine {
            let all = c.facts.table("sh/SeaCreatures").as_object();
            let name = &b.name;
            let known = { all.into_iter().flatten() }
                .filter_map(|v| v.1["sea_creatures"].as_object())
                .flatten()
                .find(|(k, _)| name.contains(k.as_str()) && name.contains('❤'));
            let Some((_, one)) = known else {
                continue;
            };
            alive += 1;
            if one["rare"] == true {
                if let Some(mob) = seen.under(b).filter(|_| c.on("mark")) {
                    c.around(mob, PURPLE);
                }
                if c.on("share") {
                    c.mark(Shape::Ring(b.at, 30.), PURPLE, false);
                }
            }
        }
        if alive == 0 {
            self.first = None;
        } else if self.first.is_none() && c.now - self.last < 60. {
            self.first = Some(c.now);
        }
        let most = c.num("barn");
        if let Some(first) = self.first.filter(|f| most > 0. && c.now - f > most * 60.)
            && c.once("barn", 60.)
        {
            c.alert(
                format!("{alive} sea creatures since {}", span(c.now - first)),
                WARN,
            );
        }
        for b in seen.beings.iter().filter(|b| b.kind == "armor_stand") {
            if c.on("spots") && b.name == "HOTSPOT" {
                c.mark(
                    Shape::Ring([b.at[0], b.at[1] - 1.5, b.at[2]], 5.),
                    PURPLE,
                    false,
                );
                c.label(b.at, "Hotspot", PURPLE);
            }
            if c.on("totems") && b.name == "Totem of Corruption" {
                let left = { seen.beings.iter() }
                    .find(|o| far(o.at, b.at) < 1.5 && o.name.starts_with("Remaining: "))
                    .and_then(|o| text::seconds(o.name.trim_start_matches("Remaining: ")));
                c.mark(Shape::Ring(b.at, 16.), BAD, false);
                if left.is_some_and(|l| l < 10) {
                    c.alert_every(30., "The totem ends", WARN);
                }
            }
        }
        // The first bait in the bag is what the rod takes.
        if c.now - self.last < 30. {
            let bait = seen
                .bag
                .iter()
                .flatten()
                .find(|t| t.plain_id().ends_with("_BAIT"));
            if let Some(t) = bait {
                let n = seen.carried().get(t.plain_id()).copied().unwrap_or(0);
                self.bait = Some((t.name.clone(), n));
            }
        }
        if self.golden > 0. && c.now > self.golden {
            self.golden = 0.;
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Gained(id, n) = event
            && c.now - self.last < 90.
            && fished(c, id)
        {
            c.count(id, *n);
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title != "Trophy Fish" || !c.on("trophies") {
            return;
        }
        for (i, t) in menu.all() {
            let have = |tier: &str| t.lore.iter().any(|l| l.contains(tier) && l.contains('✔'));
            if !t.has("Bronze") && !t.has("BRONZE") {
                continue;
            }
            let tiers = ["Bronze", "Silver", "Gold", "Diamond"];
            let n = tiers.iter().filter(|t| have(t)).count();
            let slot = c.slot(MENU + i);
            slot.text = format!("{n}/4");
            slot.color = if n == 4 { GOOD } else { WARN };
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if text.starts_with("It's a Double Hook!") {
            self.double = true;
            return;
        }
        if let Some((name, one)) = caught(c, text) {
            let (name, rare) = (name.to_string(), one["rare"] == true);
            let twice = std::mem::take(&mut self.double);
            c.times(&name);
            if twice {
                c.times(&name);
            }
            let since = c.room("since");
            let all: Vec<String> = since.keys().cloned().collect();
            for other in all {
                let n = since[&other].as_i64().unwrap_or(0) + 1;
                since.insert(other, n.into());
            }
            if rare {
                since.insert(name.clone(), 0.into());
                if c.on("rare") {
                    let twice = if twice { ", twice" } else { "" };
                    c.alert_with(format!("{name}{twice}"), PURPLE, "entity.player.levelup");
                }
            }
        }
        if let Some(l) = like(text, "*TROPHY FISH! You caught * *!") {
            let (name, tier) = l[2].rsplit_once(' ').map_or((l[2], l[1]), |(a, b)| (a, b));
            let name = format!("{} {name}", l[1])
                .trim_start_matches("a ")
                .trim()
                .to_string();
            c.times(&format!("{name}, {}", tier.to_lowercase()));
            if ["GOLD", "DIAMOND"].contains(&tier) && c.on("trophies") {
                c.alert(format!("{name}, {}", tier.to_lowercase()), WARN);
            }
        }
        if let Some(l) = like(text, "* CATCH! You caught * Coins!")
            && let Some(n) = text::num(l[1])
        {
            c.coins(n);
        }
        if text.contains(" CATCH! ") {
            c.times("Treasure");
            if text.contains("OUTSTANDING") && c.on("rare") {
                c.alert("Outstanding catch", PURPLE);
            }
        }
        if text.starts_with("You spot a Golden Fish") {
            self.golden = c.now + 180.;
            if c.on("trophies") {
                c.alert("Golden Fish", WARN);
            }
        }
        if text == "The Golden Fish is weak!" && c.on("trophies") {
            c.alert("The Golden Fish is weak", GOOD);
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if self.last == 0. || c.now - self.last > 120. {
            return;
        }
        if let Some(first) = self.first {
            row(out, "Sea creatures since", span(c.now - first));
        }
        if let Some((name, n)) = self.bait.as_ref().filter(|_| c.on("bait")) {
            tinted(out, if *n < 16 { WARN_ROW } else { None }, name, n);
        }
        if c.on("weather") {
            for name in ["Rain", "Thunder"] {
                let line = c.seen.line(&format!("{name}:"));
                if !line.is_empty() {
                    row(out, name, line);
                }
            }
        }
        if trophies(c) && self.golden > 0. {
            row(out, "Golden Fish", span(self.golden - c.now));
        }
        if c.on("since") {
            for (name, n) in &*c.room("since") {
                row(out, &format!("Since {name}"), n);
            }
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
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn sea_creatures_are_told_by_their_message() {
        let mut t = Try::new(&["sky_fishing"]);
        t.table("sh/SeaCreatures", json!({"HUB": {"sea_creatures": {"Water Hydra": {"chat_message": "The Water Hydra has come to test your strength.", "rare": true}}}}));
        t.table(
            "sh/FishingProfitItems",
            json!({"categories": {"Water": ["ROCK"]}}),
        );
        t.sky.seen().beings = vec![
            being(1, "fishing_bobber", "Wren", [0.; 3]),
            being(2, "armor_stand", "!!!", [0., 0.5, 0.]),
        ];
        t.tick();
        assert_eq!(t.alerts(), [""], "Only a sound");
        assert_eq!(t.labels(), ["!!!"]);
        t.chat("It's a Double Hook!");
        t.chat("The Water Hydra has come to test your strength.");
        assert_eq!(t.alerts(), ["Water Hydra, twice"]);
        t.hear(Event::Gained("ROCK".into(), 3));
        t.hear(Event::Gained("SWORD".into(), 3));
        t.price(&[("ROCK", 5.)]);
        assert!(
            t.tick()
                .rows("sky_fishing")
                .contains(&"Rock: 3 (15)".to_string()),
            "{:?}",
            t.rows("sky_fishing")
        );
    }
}
