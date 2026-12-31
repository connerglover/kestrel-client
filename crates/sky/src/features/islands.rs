//! What there is to find: fairy souls, relics, Trevor's animals, and the like.
use super::pre::*;

#[derive(Default)]
pub struct Islands {
    /// Which animal Trevor wants, and near which place.
    animal: Option<(String, String)>,
    /// When he has the next one.
    next: f64,
    mushrooms: BTreeMap<Cell, f64>,
    height: String,
    /// What someone who sends the player around said last, with their name and when it goes.
    told: Option<(String, String, f64)>,
}
/// People who describe a place or a thing in words and then wait.
const SENDERS: [&str; 3] = ["Tia the Fairy", "Hungry Hiker", "Treasure Hunter"];
/// Mark what isn't found yet from a list of fixed places. The closest one has its way.
fn left(c: &mut Ctx, kind: &str, all: &[Cell], name: &str, color: u32) {
    let found = c
        .room(kind)
        .get(name)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for at in all.iter().filter(|a| !found.contains(&json!(a))) {
        if far(middle(*at), c.seen.me.at) < c.num("range") {
            c.cube(*at, color, true);
            c.mark(Shape::Beam(middle(*at)), color, true);
        }
    }
}
/// The place of a list that is closest was just found.
pub fn found(c: &mut Ctx, kind: &str, all: &[Cell], name: &str) {
    let me = c.seen.me.at;
    let near = |a: &Cell| far(middle(*a), me);
    if let Some(at) = all
        .iter()
        .filter(|a| near(a) < 8.)
        .min_by(|a, b| near(a).total_cmp(&near(b)))
    {
        let list = c.room(kind).entry(name).or_insert_with(|| json!([]));
        if let Some(list) = list.as_array_mut().filter(|l| !l.contains(&json!(at))) {
            list.push(json!(at));
        }
    }
}
fn souls(c: &Ctx) -> Vec<Cell> {
    let modes = c.facts.table("neu/islands")["area_names"].as_object();
    let island = c.seen.island();
    let short = |n: &str| n.trim_start_matches("The ").to_string();
    let mode = { modes.into_iter().flatten() }
        .find(|m| m.1.as_str().is_some_and(|n| short(n) == short(island)))
        .map(|m| m.0.as_str());
    let mode = mode.or(match island {
        "Gold Mine" => Some("mining_1"),
        "Galatea" => Some("foraging_2"),
        _ => None,
    });
    let all = mode.and_then(|m| c.facts.table("neu/fairy_souls")[m].as_array());
    all.into_iter()
        .flatten()
        .filter_map(|p| place(p.as_str()?))
        .collect()
}
fn relics(c: &Ctx) -> Vec<Cell> {
    c.facts
        .island(c.seen.island())
        .map(|i| i.tagged("SPIDER_RELIC").map(|s| s.at).collect())
        .unwrap_or_default()
}
impl Feature for Islands {
    fn id(&self) -> &'static str {
        "sky_islands"
    }
    fn arrived(&mut self, _: &mut Ctx) {
        self.mushrooms.clear();
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        let island = seen.island().to_string();
        if c.on("souls") {
            left(c, "souls", &souls(c), &island, PURPLE);
        }
        if c.on("relics") && island == "Spider's Den" {
            left(c, "relics", &relics(c), &island, WARN);
        }
        if island == "Deep Caverns" && c.on("parkour") {
            let way = c.facts.table("sh/DeepCavernsParkour")["locations"].as_array();
            let way: Vec<Cell> = way
                .into_iter()
                .flatten()
                .filter_map(|p| place(p.as_str()?))
                .collect();
            // Only for those who are on it.
            if way.iter().any(|p| far(middle(*p), seen.me.at) < 5.) {
                c.route(&way, 4);
            }
        }
        if !island.contains("Farming Islands") {
            return;
        }
        if c.on("trevor") {
            if let Some((rarity, area)) = &self.animal {
                let spot = c.facts.island(&island).and_then(|i| {
                    let good = i.spots.iter().filter(|s| s.name.eq_ignore_ascii_case(area));
                    good.min_by(|a, b| {
                        far(middle(a.at), seen.me.at).total_cmp(&far(middle(b.at), seen.me.at))
                    })
                    .map(|s| s.at)
                });
                let animal = { seen.beings.iter() }.find(|b| {
                    b.kind == "armor_stand"
                        && b.name.to_lowercase().contains(&rarity.to_lowercase())
                });
                if let Some(mob) = animal.and_then(|a| seen.under(a)) {
                    c.around(mob, GOOD);
                    c.label(mob.middle(), "Trevor's animal", GOOD);
                } else if let Some(at) = spot {
                    c.label(
                        [f64::from(at[0]), f64::from(at[1]) + 3., f64::from(at[2])],
                        format!("{area} {}", self.height),
                        WARN,
                    );
                }
            }
            if self.next > 0. && c.now > self.next {
                self.next = 0.;
                c.alert("Trevor has a new animal", GOOD);
            }
        }
        self.mushrooms.retain(|_, at| c.now - *at < 3.);
        if c.on("mushrooms") {
            for at in self.mushrooms.keys() {
                c.cube(*at, GOOD, false);
            }
        }
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        if let Event::Particle { kind, at, .. } = event
            && kind == "entity_effect"
            && c.seen.area().contains("Glowing Mushroom Cave")
            && c.world.block(cell(*at)).is("mushroom")
        {
            self.mushrooms.insert(cell(*at), c.now);
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let island = c.seen.island().to_string();
        if text == "You have already found that Fairy Soul!"
            || text == "SOUL! You found a Fairy Soul!"
        {
            found(c, "souls", &souls(c), &island);
        } else if like(text, "+* Coins! (*/28 Relics)").is_some()
            || text.starts_with("You've already found this relic!")
        {
            found(c, "relics", &relics(c), &island);
        } else if text.starts_with("You've already found all the relics!") {
            let all = relics(c);
            c.room("relics").insert(island, json!(all));
        }
        if let Some((who, said)) = text.strip_prefix("[NPC] ").and_then(|t| t.split_once(": "))
            && SENDERS.contains(&who)
        {
            let said = said.trim_start_matches(|c: char| !c.is_alphanumeric());
            // Tia talks a lot, but only this says where to go.
            if who != "Tia the Fairy" || said.contains("relay") || said.contains("Scarleton") {
                self.told = Some((who.into(), said.into(), c.now + 1800.));
            }
        }
        if let Some(l) = like(text, "[NPC] Trevor: You can find your * animal near the *.") {
            self.animal = Some((l[0].into(), l[1].into()));
            self.height.clear();
            // Finnegan makes him quicker.
            let mayor = c.prices.election["mayor"]["name"].as_str().unwrap_or("");
            self.next = c.now + if mayor == "Finnegan" { 30. } else { 60. };
        } else if let Some(l) = like(text, "Killing the animal rewarded you * pelts.").or(like(
            text,
            "Your mob died randomly, you are rewarded * pelts.",
        )) {
            self.animal = None;
            let n = text::num(l[0]).unwrap_or(0.) as i64;
            let old = c.kept()["pelts"].as_i64().unwrap_or(0);
            c.kept_map().insert("pelts".into(), (old + n).into());
        } else if text == "You ran out of time and the animal disappeared!" {
            self.animal = None;
        } else if let Some(l) = like(text, "The target is around * blocks *, at a*") {
            self.height = format!("{} {}", l[0], l[1]);
        } else if text == "You are at the exact height!" {
            self.height = "same height".into();
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if let Some((who, said, _)) = self.told.as_ref().filter(|t| c.on("told") && c.now < t.2) {
            row(out, "", who);
            let mut line = String::new();
            for word in said.split(' ') {
                if line.chars().count() + word.chars().count() > 34 {
                    row(out, &std::mem::take(&mut line), "");
                }
                line = format!("{line} {word}").trim().into();
            }
            row(out, &line, "");
        }
        if c.seen.island().contains("Farming Islands") && c.on("trevor") {
            if let Some((rarity, area)) = &self.animal {
                row(
                    out,
                    &format!("{} animal", text::title(&rarity.to_lowercase())),
                    area,
                );
            }
            if self.next > c.now {
                row(out, "Next animal", span(self.next - c.now));
            }
            if let Some(n) = c.kept()["pelts"].as_i64() {
                row(out, "Pelts", long(n as f64));
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let island = c.seen.island().to_string();
        for (kind, name, all) in [
            ("souls", "Fairy souls", souls(c)),
            ("relics", "Relics", relics(c)),
        ] {
            if !all.is_empty() {
                let n = c
                    .room(kind)
                    .get(&island)
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                row(out, &format!("{name} here"), format!("{n}/{}", all.len()));
            }
        }
        nothing(
            out,
            "Sparrow learns which ones you have when you click them.",
        );
        button(out, "I have all here");
        button(out, "Forget what I found here");
        if let Some((who, ..)) = &self.told {
            button(out, &format!("Done with {who}"));
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        if button.starts_with("Done with ") {
            self.told = None;
        }
        let island = c.seen.island().to_string();
        let (souls, relics) = (souls(c), relics(c));
        for (kind, all) in [("souls", souls), ("relics", relics)] {
            match button {
                "I have all here" if !all.is_empty() => {
                    _ = c.room(kind).insert(island.clone(), json!(all))
                }
                "Forget what I found here" => _ = c.room(kind).remove(&island),
                _ => {}
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{live::Text, tests::*};

    #[test]
    fn found_souls_are_left_out() {
        let mut t = Try::new(&["sky_islands"]);
        t.table("neu/islands", json!({"area_names": {"hub": "Hub"}}));
        t.table("neu/fairy_souls", json!({"hub": ["1,2,3", "40,2,3"]}));
        t.set("sky_islands", "souls", json!(true));
        t.sky.seen().sky.island = Text::new("Hub");
        t.sky.seen().me.at = [2., 2., 3.];
        let beams = |t: &mut Try| {
            t.tick()
                .sky
                .shown()
                .marks
                .iter()
                .filter(|m| matches!(m.shape, Shape::Beam(_)))
                .count()
        };
        assert_eq!(beams(&mut t), 2);
        t.chat("SOUL! You found a Fairy Soul!");
        assert_eq!(beams(&mut t), 1);
    }
    #[test]
    fn a_place_in_words_stays_on_the_hud() {
        let mut t = Try::new(&["sky_islands"]);
        t.chat("[NPC] Tia the Fairy: ✆ The next relay is on top of the Auction House.");
        t.chat("[NPC] Tia the Fairy: ✆ Thank you!");
        let rows = t.tick().rows("sky_islands");
        assert_eq!(rows[0], ": Tia the Fairy", "{rows:?}");
        assert!(rows[1].starts_with("The next relay is on top of the") && rows.len() == 3);
        t.sky.press("sky_islands", "Done with Tia the Fairy", "");
        assert!(t.tick().rows("sky_islands").is_empty());
    }
}
