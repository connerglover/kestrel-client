//! What things are worth: below what an item says, for a whole chest or trade, and over time.
use super::pre::*;
use crate::value;

#[derive(Default)]
pub struct Prices {
    chest: Vec<(String, f64)>,
    sum: f64,
    /// What the other side of a trade gives.
    theirs: Option<f64>,
    asked: String,
}
impl Prices {
    fn add(&mut self, c: &Ctx, name: String, worth: f64) {
        let _ = c;
        if worth > 0. {
            self.sum += worth;
            match self.chest.iter_mut().find(|o| o.0 == name) {
                Some(old) => old.1 += worth,
                None => self.chest.push((name, worth)),
            }
        }
    }
}
/// Menus that hold the player's own things.
fn holds(title: &str) -> bool {
    let named = [
        "Chest",
        "Ender Chest",
        "Backpack",
        "Personal Vault",
        "Rift Storage",
        "Minion",
    ];
    named.iter().any(|n| title.contains(n)) && !title.contains("Chest Menu")
}
impl Feature for Prices {
    fn id(&self) -> &'static str {
        "sky_prices"
    }
    fn tick(&mut self, _: &mut Ctx) {
        self.chest.clear();
        (self.sum, self.theirs) = (0., None);
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        if menu.title.starts_with("You  ") && c.on("trade") {
            // The player has the four columns on the left.
            let mut theirs = 0.;
            for (at, thing) in menu.all() {
                let coins = thing.name.strip_suffix(" coins").and_then(text::num);
                let worth = coins.unwrap_or_else(|| value::whole(thing, c.facts, c.prices));
                match at % 9 {
                    0..=3 if at < 45 => self.add(c, thing.name.clone(), worth),
                    5..=8 if at < 45 => theirs += worth,
                    _ => {}
                }
            }
            self.theirs = Some(theirs);
            return;
        }
        if !c.on("chest") {
            return;
        }
        let sack = menu.title.ends_with("Sack");
        if !sack && !holds(&menu.title) {
            return;
        }
        for (_, thing) in menu.all() {
            if sack {
                let have = thing
                    .line("Stored: ")
                    .and_then(|l| text::num(l.split('/').next()?));
                let id = c.facts.find(&thing.name);
                if let (Some(n), Some(one)) = (have, id.and_then(|id| c.worth(id))) {
                    self.add(c, thing.name.clone(), n * one);
                }
            } else {
                self.add(
                    c,
                    thing.name.clone(),
                    value::whole(thing, c.facts, c.prices),
                );
            }
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if let Some(theirs) = self.theirs {
            row(out, "You give", short(self.sum));
            let tint = if theirs >= self.sum {
                GOOD_ROW
            } else {
                BAD_ROW
            };
            tinted(out, tint, "You get", short(theirs));
            return;
        }
        if self.sum > 0. {
            row(out, "Worth", short(self.sum));
            self.chest.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (name, worth) in self.chest.iter().take(c.num("lines") as usize) {
                row(out, name, short(*worth));
            }
        }
    }
    fn tip(&mut self, c: &mut Ctx, thing: &Thing, out: &mut Vec<Line>) {
        let id = thing.id();
        // Things in menus are written like items but have no name of their own.
        let id = if id.is_empty() {
            let named = c
                .seen
                .menu
                .as_ref()
                .is_some_and(|m| m.title.ends_with("Sack") || m.title.starts_with("Bazaar"));
            match c.facts.find(&thing.name) {
                Some(id) if named => id.to_string(),
                _ => return,
            }
        } else {
            id
        };
        let many = f64::from(thing.count.max(1));
        let mut add = |label: &str, one: f64, color: u32| {
            let value = if many > 1. && c.on("all") {
                format!("{} ({} each)", short(one * many), short(one))
            } else {
                short(one)
            };
            out.push(Line {
                label: label.into(),
                value,
                color,
            });
        };
        if let Some(good) = c.prices.good(&id).filter(|_| c.on("bazaar")) {
            if good.buy > 0. {
                add("Bazaar buy", good.buy, WARN);
            }
            if good.sell > 0. {
                add("Bazaar sell", good.sell, WARN);
            }
        } else if let Some(low) = c.prices.low(&id).filter(|_| c.on("auction")) {
            add("Lowest auction", low, WARN);
        }
        if let Some(usual) = c.prices.history.usual(&id, 7).filter(|_| c.on("usual")) {
            add("Usual price", usual, GRAY);
        }
        let npc = c.prices.npc(&id);
        if npc > 0. && c.on("npc") {
            add("NPC", npc, GRAY);
        }
        if c.on("craft")
            && let Some(cost) = value::made(&id, c.facts, c.prices)
        {
            let gain = c.prices.worth(&id).is_some_and(|w| w > cost);
            add("Craft cost", cost, if gain { GOOD } else { GRAY });
        }
        let motes = c.prices.official.get(&id).map_or(0., |o| o.motes);
        if motes > 0. && c.on("motes") {
            add("Motes", motes, PURPLE);
        }
        let costs = &c.facts.table("neu/essencecosts")[thing.plain_id()];
        let next = thing.stars() + 1;
        if c.on("star")
            && let Some(n) = costs[next.to_string()].as_f64()
        {
            let kind = costs["type"].as_str().unwrap_or("");
            let worth = c
                .worth(&format!("ESSENCE_{}", kind.to_uppercase()))
                .unwrap_or(0.)
                * n;
            let value = format!("{} {kind} essence ({})", long(n), short(worth));
            out.push(Line {
                label: "Next star".into(),
                value,
                color: PURPLE,
            });
        }
        if c.on("item") {
            let parts = value::parts(thing, c.facts, c.prices);
            if parts.len() > 1 {
                let sum: f64 = parts.iter().map(|p| p.1).sum();
                out.push(Line {
                    label: "With upgrades".into(),
                    value: short(sum),
                    color: GOOD,
                });
                for (name, worth) in parts.iter().skip(1).take(c.num("parts") as usize) {
                    let label = format!("  {name}");
                    out.push(Line {
                        label,
                        value: short(*worth),
                        color: GRAY,
                    });
                }
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Name of an item", "Look up");
        if self.asked.is_empty() {
            nothing(
                out,
                "Prices of the last 30 days, one for each day you played.",
            );
            return;
        }
        let Some(id) = c.facts.find(&self.asked).map(str::to_string) else {
            nothing(out, "No item has this name.");
            return;
        };
        let days = c.prices.history.0.get(&id).cloned().unwrap_or_default();
        let most = days.iter().map(|d| d.1).fold(0., f64::max);
        if most > 0. {
            let bars = days.iter().map(|d| ((d.1 / most) as f32, false)).collect();
            out.push(Row::Chart(
                format!("{}, up to {}", c.name(&id), short(most)),
                bars,
            ));
        }
        for (label, one) in [
            ("Now", c.worth(&id)),
            ("Usual this week", c.prices.history.usual(&id, 7)),
            ("Usual this month", c.prices.history.usual(&id, 30)),
            ("Craft cost", value::made(&id, c.facts, c.prices)),
        ] {
            if let Some(one) = one {
                row(out, label, short(one));
            }
        }
    }
    fn press(&mut self, _: &mut Ctx, _: &str, typed: &str) {
        self.asked = typed.trim().into();
    }
}
