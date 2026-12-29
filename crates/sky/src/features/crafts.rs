//! What is still missing to make something, and what minions earn.
use super::pre::*;
use crate::facts::{Facts, Way};
use std::collections::HashMap;

#[derive(Default)]
pub struct Crafts {
    /// Each part: how deep, its id, how many are there and how many it takes.
    tree: Vec<(usize, String, f64, f64)>,
    /// What has to be bought or farmed.
    left: BTreeMap<String, [f64; 2]>,
    coins: f64,
    at: f64,
}
/// What minions make that isn't one of what they are called.
const MINIONS: &[(&str, &str, f64)] = &[
    ("ZOMBIE", "ROTTEN_FLESH", 1.),
    ("REVENANT", "ROTTEN_FLESH", 3.),
    ("SKELETON", "BONE", 1.),
    ("SPIDER", "STRING", 1.),
    ("SPIDER", "SPIDER_EYE", 0.5),
    ("CAVESPIDER", "STRING", 0.5),
    ("CAVESPIDER", "SPIDER_EYE", 1.),
    ("TARANTULA", "STRING", 3.16),
    ("TARANTULA", "SPIDER_EYE", 1.),
    ("CREEPER", "SULPHUR", 1.),
    ("ENDERMAN", "ENDER_PEARL", 1.),
    ("VOIDLING", "OBSIDIAN", 1.),
    ("BLAZE", "BLAZE_ROD", 1.),
    ("GHAST", "GHAST_TEAR", 1.),
    ("SLIME", "SLIME_BALL", 1.8),
    ("MAGMA_CUBE", "MAGMA_CREAM", 1.8),
    ("PIG", "PORK", 1.),
    ("COW", "RAW_BEEF", 1.),
    ("COW", "LEATHER", 1.),
    ("CHICKEN", "RAW_CHICKEN", 1.),
    ("CHICKEN", "FEATHER", 1.),
    ("SHEEP", "MUTTON", 1.),
    ("SHEEP", "WOOL", 1.),
    ("RABBIT", "RABBIT", 1.),
    ("SNOW", "SNOW_BALL", 4.),
    ("CLAY", "CLAY_BALL", 4.),
    ("GLOWSTONE", "GLOWSTONE_DUST", 3.),
    ("LAPIS", "INK_SACK-4", 6.),
    ("REDSTONE", "REDSTONE", 4.5),
    ("QUARTZ", "QUARTZ", 1.),
    ("MITHRIL", "MITHRIL_ORE", 2.),
    ("HARD_STONE", "HARD_STONE", 2.),
    ("ICE", "ICE", 1.),
    ("IRON", "IRON_INGOT", 1.),
    ("GOLD", "GOLD_INGOT", 1.),
    ("COCOA", "INK_SACK-3", 3.),
    ("MELON", "MELON", 5.),
    ("CARROT", "CARROT_ITEM", 3.),
    ("POTATO", "POTATO_ITEM", 3.),
    ("NETHER_WARTS", "NETHER_STALK", 3.),
    ("FISHING", "RAW_FISH", 0.5),
];
/// Put an item on the list of things to make. Another plugin's button can do that too.
pub fn want(c: &mut Ctx, id: &str, n: i64) {
    let keep = c.keep.of("sky_crafts");
    if !keep["wanted"].is_object() {
        *keep = json!({"wanted": {}});
    }
    keep["wanted"][id] = n.into();
}
struct Search<'a> {
    facts: &'a Facts,
    /// Parts that the bazaar sells don't have to be made.
    whole: Option<&'a crate::prices::Prices>,
    have: HashMap<String, f64>,
    out: Crafts,
}
impl Search<'_> {
    fn part(&mut self, id: &str, n: f64, path: &mut Vec<String>) {
        let have = self.have.entry(id.into()).or_insert(0.);
        // What was asked for itself is wanted new.
        let used = if path.is_empty() { 0. } else { have.min(n) };
        *have -= used;
        self.out.tree.push((path.len(), id.into(), used, n));
        let left = n - used;
        let sold = !path.is_empty() && self.whole.is_some_and(|p| p.good(id).is_some());
        let ways = self.facts.item(id).map(|i| &i.ways[..]).unwrap_or(&[]);
        let way = ways.iter().find(|w| {
            matches!(w.way, Way::Craft | Way::Forge | Way::Shop)
                && !w.needs.iter().any(|n| path.contains(&n.0) || n.0 == id)
        });
        let Some(way) =
            way.filter(|_| left > 0. && !sold && path.len() < 8 && self.out.tree.len() < 400)
        else {
            let one = self.out.left.entry(id.into()).or_default();
            one[0] += used;
            one[1] += n;
            return;
        };
        let times = (left / way.count.max(1.)).ceil();
        self.out.coins += way.coins * times;
        path.push(id.into());
        for (part, each) in &way.needs {
            if part == "SKYBLOCK_COIN" {
                self.out.coins += each * times;
            } else {
                self.part(part, each * times, path);
            }
        }
        path.pop();
    }
}
impl Crafts {
    fn look(&mut self, c: &mut Ctx) {
        let all: Vec<(String, f64)> = c
            .room("wanted")
            .iter()
            .map(|(id, n)| (id.clone(), n.as_f64().unwrap_or(1.)))
            .collect();
        let mut have: HashMap<String, f64> = HashMap::new();
        // Only what can be needed at all, as looking through every chest takes a while.
        let mut todo: Vec<String> = all.iter().map(|a| a.0.clone()).collect();
        while let Some(id) = todo.pop() {
            if have.len() > 600 || have.contains_key(&id) {
                continue;
            }
            have.insert(id.clone(), c.owned(&id) as f64);
            let ways = c.facts.item(&id).map(|i| &i.ways[..]).unwrap_or(&[]);
            todo.extend(
                ways.iter()
                    .flat_map(|w| w.needs.iter().map(|n| n.0.clone())),
            );
        }
        let whole = c.on("bazaar").then_some(c.prices);
        let mut search = Search {
            facts: c.facts,
            whole,
            have,
            out: Self::default(),
        };
        for (id, n) in &all {
            search.part(id, *n, &mut Vec::new());
        }
        *self = Self {
            at: c.now,
            ..search.out
        };
    }
    fn missing(&self) -> impl Iterator<Item = (&String, f64)> {
        self.left
            .iter()
            .map(|(id, [have, n])| (id, n - have))
            .filter(|l| l.1 > 0.)
    }
}
impl Feature for Crafts {
    fn id(&self) -> &'static str {
        "sky_crafts"
    }
    fn tick(&mut self, c: &mut Ctx) {
        if self.at == 0. || c.now - self.at > 1. {
            self.look(c);
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let id = t.id();
        let Some((kind, _)) = id.split_once("_GENERATOR_").filter(|_| c.on("minions")) else {
            return;
        };
        let time = t
            .line("Time Between Actions: ")
            .and_then(|l| text::num(l.trim_end_matches('s')));
        let Some(time) = time.filter(|t| *t > 0.) else {
            return;
        };
        // It works every second time and places or spawns something the other times.
        let day = 86400. / (time * 2.);
        let own = MINIONS.iter().filter(|m| m.0 == kind);
        let mut sum: f64 = own.map(|m| c.worth(m.1).unwrap_or(0.) * m.2 * day).sum();
        if sum == 0. {
            sum = c.worth(kind).unwrap_or(0.) * day;
        }
        if sum > 0. {
            out.push(Line {
                label: "In a day".into(),
                value: format!("About {}", short(sum)),
                color: WARN,
            });
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if self.tree.is_empty() {
            return;
        }
        if c.on("goal") {
            for (_, id, _, n) in self.tree.iter().filter(|t| t.0 == 0) {
                row(out, &c.name(id), long(*n));
            }
        }
        let mut all: Vec<_> = self
            .missing()
            .map(|(id, n)| (c.prices.cost(id).unwrap_or(0.) * n, id, n))
            .collect();
        if all.is_empty() {
            tinted(out, GOOD_ROW, "Everything is there", "");
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, id, _) in all.iter().take(c.num("lines") as usize) {
            let [have, n] = self.left[*id];
            row(out, &c.name(id), format!("{}/{}", short(have), short(n)));
        }
        if c.on("cost") && !all.is_empty() {
            row(
                out,
                "To buy the rest",
                short(all.iter().map(|a| a.0).sum::<f64>() + self.coins),
            );
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Name, with how many before it", "Add");
        if self.tree.is_empty() {
            nothing(out, "Add something you want to make.");
            return;
        }
        for (_, id, _, _) in self.tree.iter().filter(|t| t.0 == 0) {
            button(out, &format!("Remove {}", c.name(id)));
        }
        head(out, &["What", "You have", "Needed", "Costs"]);
        for (deep, id, have, n) in &self.tree {
            let name = format!("{}{}", "  ".repeat(*deep), c.name(id));
            let cost = c
                .prices
                .cost(id)
                .map_or(String::new(), |p| short(p * (n - have)));
            cells(
                out,
                if have >= n { GOOD_ROW } else { None },
                vec![name, long(*have), long(*n), cost],
            );
        }
        if self.coins > 0. {
            row(out, "Coins for people", short(self.coins));
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        if let Some(name) = button.strip_prefix("Remove ") {
            let id = c
                .room("wanted")
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .into_iter()
                .find(|id| c.name(id) == name);
            if let Some(id) = id {
                c.room("wanted").remove(&id);
            }
        } else if button == "Add" {
            let (n, name) = match typed.trim().split_once(' ') {
                Some((n, name)) if super::items::sum(n).is_some() => {
                    (super::items::sum(n).unwrap_or(1.), name)
                }
                _ => (1., typed.trim()),
            };
            if let Some(id) = super::items::search(c, name).first() {
                want(c, id, n.clamp(1., 1e6) as i64);
            }
        }
        self.at = 0.;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{facts::*, tests::*};

    #[test]
    fn parts_that_are_there_are_not_needed_again() {
        let mut t = Try::new(&["sky_crafts"]);
        t.set("sky_crafts", "bazaar", json!(false));
        let way = |needs: &[(&str, f64)]| {
            vec![Recipe {
                count: 1.,
                needs: needs.iter().map(|n| (n.0.into(), n.1)).collect(),
                ..Default::default()
            }]
        };
        let all = [
            ("SWORD", way(&[("BLOCK", 2.), ("STICK", 1.)])),
            ("BLOCK", way(&[("IRON", 9.)])),
            // Going back must not go on for ever.
            ("IRON", way(&[("BLOCK", 1.)])),
            ("STICK", vec![]),
        ];
        for (id, ways) in all {
            t.sky.facts.items.insert(
                id.into(),
                Item {
                    name: text::title(id),
                    ways,
                    ..Default::default()
                },
            );
        }
        t.price(&[("IRON", 10.), ("STICK", 1.)]);
        t.sky.seen().bag = vec![Some(std::sync::Arc::new(Thing {
            count: 1,
            ..thing("Block", json!({"id": "BLOCK"}), &[])
        }))];
        t.sky.press("sky_crafts", "Add", "2 sword");
        let rows = t.tick().rows("sky_crafts");
        assert!(rows.contains(&"Iron: 0/27".into()), "{rows:?}");
        assert!(rows.contains(&"To buy the rest: 272".into()), "{rows:?}");
        t.sky.press("sky_crafts", "Remove Sword", "");
        assert!(t.tick().rows("sky_crafts").is_empty());
    }
}
