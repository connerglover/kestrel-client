//! What the chests at the end of a dungeon are worth, and what can go.
use super::pre::*;

#[derive(Default)]
pub struct Loot {
    /// Each chest of a run with its profit and what is in it.
    #[allow(clippy::type_complexity)]
    chests: Vec<(String, f64, Vec<(String, f64)>)>,
    counted: String,
}
const CHESTS: &[&str] = &[
    "Wood", "Iron", "Gold", "Diamond", "Emerald", "Obsidian", "Bedrock", "Free", "Paid",
];

/// What a line in a chest's own list is worth.
fn worth(c: &Ctx, line: &str) -> Option<(String, f64)> {
    if let Some(l) = like(line, "Enchanted Book (*)") {
        let (name, level) = l[0].rsplit_once(' ')?;
        let level = text::level(level);
        let id = name
            .to_uppercase()
            .replace([' ', '-'], "_")
            .replace('\'', "");
        let both = [format!("ULTIMATE_{id};{level}"), format!("{id};{level}")];
        let price = both.iter().find_map(|id| c.worth(id)).unwrap_or(0.);
        return Some((l[0].into(), price));
    }
    if let Some((name, n)) = line.rsplit_once(" x")
        && let Some(n) = text::num(n)
    {
        let id = match name.strip_suffix(" Essence") {
            Some(kind) => format!("ESSENCE_{}", kind.to_uppercase()),
            None => c.facts.find(name).unwrap_or("").to_string(),
        };
        return Some((line.into(), c.worth(&id).unwrap_or(0.) * n));
    }
    let name = line.trim_start_matches("Shiny ");
    let id = c.facts.find(name)?;
    Some((line.into(), c.worth(id).unwrap_or(0.)))
}
fn cost(c: &Ctx, line: &str) -> f64 {
    match line.strip_suffix(" Coins") {
        Some(n) => text::num(n).unwrap_or(0.),
        None if line == "Dungeon Chest Key" && c.on("key") => {
            c.prices.cost("DUNGEON_CHEST_KEY").unwrap_or(0.)
        }
        None => 0.,
    }
}
impl Loot {
    /// The menu of a run: every chest is one item that lists its contents.
    fn read(&mut self, c: &mut Ctx, menu: &Menu) {
        let mut at = Vec::new();
        for (i, t) in menu.all() {
            let name = t.name.trim_end_matches(" Chest");
            let Some(from) = t
                .lore
                .iter()
                .position(|l| l.trim() == "Contents")
                .filter(|_| CHESTS.contains(&name))
            else {
                continue;
            };
            let things = t.lore[from + 1..].iter().map(|l| l.trim());
            let inside: Vec<_> = things
                .take_while(|l| !l.is_empty())
                .filter_map(|l| worth(c, l))
                .collect();
            let from = t.lore.iter().position(|l| l.trim() == "Cost");
            let costs = t
                .lore
                .iter()
                .skip(from.map_or(usize::MAX, |f| f + 1))
                .map(|l| l.trim());
            let cost: f64 = costs
                .take_while(|l| !l.is_empty())
                .map(|l| cost(c, l))
                .sum();
            let sum = inside.iter().map(|i| i.1).sum::<f64>() - cost;
            self.chests.push((name.into(), sum, inside));
            at.push((i, sum));
        }
        at.sort_by(|a, b| b.1.total_cmp(&a.1));
        for ((i, sum), color) in at.iter().zip([GOOD, WARN]) {
            if *sum > 0. && c.on("best") {
                c.paint(MENU + i, color);
            }
        }
        for (i, sum) in at {
            let slot = c.slot(MENU + i);
            slot.low = short(sum);
        }
    }
    /// One open chest.
    fn open(&mut self, c: &mut Ctx, menu: &Menu) {
        let mut inside = Vec::new();
        let mut paid = 0.;
        for (_, t) in menu.all().filter(|(i, _)| *i < 45) {
            if t.name == "Open Reward Chest" {
                paid = t.lore.iter().map(|l| cost(c, l.trim())).sum();
                continue;
            }
            let essence = worth(c, &t.name).filter(|w| w.0.contains(" x"));
            let sum = essence.map_or_else(|| crate::value::whole(t, c.facts, c.prices), |e| e.1);
            if sum > 0. {
                inside.push((t.name.clone(), sum));
            }
        }
        let sum = inside.iter().map(|i| i.1).sum::<f64>() - paid;
        self.chests
            .push((menu.title.trim_end_matches(" Chest").into(), sum, inside));
    }
}
impl Feature for Loot {
    fn id(&self) -> &'static str {
        "sky_loot"
    }
    fn tick(&mut self, c: &mut Ctx) {
        self.chests.clear();
        let seen = c.seen;
        if seen.floor().is_empty() {
            return;
        }
        for b in &seen.beings {
            if c.on("starred") && b.kind == "armor_stand" && b.name.contains('✯') {
                if let Some(mob) = seen.under(b) {
                    c.around(mob, c.color("star_tint"));
                }
            } else if c.on("mates") && b.player() && b.name != seen.me.name {
                let mut mates = seen.tab.iter().filter_map(|l| super::dungeon::mate(l));
                if let Some(mate) = mates.find(|m| m.0 == b.name) {
                    c.around(b, class(&mate.1));
                }
            }
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        let title = &*menu.title;
        if is(title, "*Catacombs - *") || title.starts_with("Kuudra - ") {
            self.read(c, menu);
            return;
        }
        if CHESTS.contains(&title.trim_end_matches(" Chest")) {
            self.open(c, menu);
            return;
        }
        if title.ends_with("Croesus") && c.on("croesus") {
            for (i, t) in menu
                .all()
                .filter(|(_, t)| t.name.contains("Catacombs") || t.name.contains("Kuudra"))
            {
                if t.has("No more chests to open!") || t.has("No more Chests to open!") {
                    c.slot(MENU + i).hidden = true;
                } else if t.has("Opened Chest:") || t.has("Opened chest:") {
                    c.paint(MENU + i, WARN);
                } else {
                    c.paint(MENU + i, GOOD);
                }
            }
        }
        if title == "Salvage Items" && c.on("salvage") {
            for (i, t) in c.seen.bag.iter().take(36).enumerate() {
                let Some(t) = t.as_deref() else {
                    continue;
                };
                let boost = t.number("baseStatBoostPercentage");
                if boost > 0. && !t.dear() {
                    c.paint(i, if boost >= 50. { WARN } else { GOOD });
                }
            }
        }
        if ["Spirit Leap", "Teleport to Player"].contains(&title) && c.on("leap") {
            let mates: Vec<_> = c
                .seen
                .tab
                .iter()
                .filter_map(|l| super::dungeon::mate(l))
                .collect();
            for (i, t) in menu.all() {
                if let Some(mate) = mates.iter().find(|m| m.0 == t.name) {
                    let slot = c.slot(MENU + i);
                    slot.back = 0xa000_0000 | class(&mate.1);
                    slot.text = mate.1.chars().take(1).collect();
                    slot.low = t.name.chars().take(5).collect();
                }
            }
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        // `RARE REWARD! Kit found a Necron's Handle in their Bedrock Chest!`
        if let Some(l) = like(text, "RARE REWARD! * found a* in their * Chest!")
            && l[0].contains(&c.seen.me.name)
        {
            c.alert_with(
                l[1].trim_start_matches("n ").trim().to_string(),
                PURPLE,
                "entity.player.levelup",
            );
        }
        if text.contains("EXTRA STATS") {
            self.counted.clear();
        }
    }
    fn click(&mut self, c: &mut Ctx, press: &Press) -> bool {
        // What the player opens counts, once for each run.
        let opens = press
            .thing
            .as_ref()
            .is_some_and(|t| t.name == "Open Reward Chest" && !t.has("Already opened!"));
        if let Some((name, sum, _)) = self.chests.first().filter(|_| opens) {
            let key = format!("{name} {sum}");
            if self.counted != key {
                self.counted = key;
                c.coins(*sum);
                c.times(&format!("{name} chest"));
            }
        }
        false
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        self.chests.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, sum, inside) in &self.chests {
            tinted(
                out,
                if *sum >= 0. { GOOD_ROW } else { BAD_ROW },
                name,
                short(*sum),
            );
            if c.on("inside") && self.chests.len() == 1
                || self.chests.first().is_some_and(|f| f.0 == *name)
            {
                for (name, worth) in inside.iter().filter(|i| i.1 > 0.) {
                    row(out, &format!("  {name}"), short(*worth));
                }
            }
        }
        let left = text::num(c.seen.line("Unclaimed chests:")).unwrap_or(0.);
        let most = c.num("most");
        if left > 0. && c.on("left") {
            tinted(
                out,
                if left >= most { BAD_ROW } else { None },
                "Chests to open",
                format!("{left:.0}"),
            );
            if left >= most && c.once("left", 600.) {
                c.alert(format!("{left:.0} chests wait for you"), WARN);
            }
        }
        if c.on("meter") {
            for line in c
                .seen
                .tab
                .iter()
                .filter_map(|l| l.trim().strip_prefix("RNG Meter: "))
            {
                row(out, "RNG meter", line);
            }
        }
        if c.on("sum") {
            c.tally_rows(out);
        }
    }
}
/// Each class has its color, as most players know them.
pub fn class(name: &str) -> u32 {
    match name {
        "Archer" => 0xff8c2e,
        "Berserk" => 0xe0413a,
        "Healer" => 0xe86fd0,
        "Mage" => 0x4fb8ff,
        "Tank" => 0x3fae49,
        _ => GRAY,
    }
}
