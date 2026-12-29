//! What an item doesn't say itself, and what it says at too much length.
use super::pre::*;

#[derive(Default)]
pub struct Tooltips;

/// Counted by the item itself: the field, what it counts, and how it reads.
const COUNTS: &[(&str, &str)] = &[
    ("stats_book", "Book of Stats"),
    ("zombie_kills", "Zombies killed"),
    ("spider_kills", "Spiders killed"),
    ("eman_kills", "Endermen killed"),
    ("blaze_kills", "Blazes killed"),
    ("sword_kills", "Kills"),
    ("expertise_kills", "Sea creatures killed"),
    ("champion_combat_xp", "Champion experience"),
    ("hecatomb_s_runs", "S runs"),
    ("compact_blocks", "Blocks for Compact"),
    ("farmed_cultivating", "Crops for Cultivating"),
    ("mined_crops", "Crops broken"),
    ("absorb_logs_chopped", "Logs for Absorb"),
    ("toxophilite_combat_xp", "Toxophilite experience"),
    ("runic_kills", "Runic kills"),
    ("blood_god_kills", "Crest kills"),
    ("yogsKilled", "Yogs killed"),
    ("raider_kills", "Raider kills"),
    ("winning_bid", "Paid for it"),
];
/// The enchantment as the collections name it, with its own list.
fn about<'a>(c: &'a Ctx, id: &str) -> Option<&'a Value> {
    let all = c.facts.table("sh/Enchants");
    let of = |list: &str| all[list].as_object()?.values().find(|e| e["nbtName"] == id);
    of("NORMAL")
        .or_else(|| of("ULTIMATE"))
        .or_else(|| of("STACKING"))
}
fn name(c: &Ctx, id: &str) -> String {
    let known = about(c, id).and_then(|a| a["loreName"].as_str());
    known.map_or_else(
        || text::title(id.trim_start_matches("ultimate_")),
        Into::into,
    )
}
/// The lines that tell about enchantments: from the first one that names one to the next empty
/// line.
fn told(thing: &Thing, names: &[String]) -> Option<std::ops::Range<usize>> {
    let names_one = |l: &String| names.iter().any(|n| l.trim().starts_with(&**n));
    let from = thing.lore.iter().position(names_one)?;
    let to = thing.lore[from..].iter().position(|l| l.trim().is_empty());
    Some(from..to.map_or(thing.lore.len(), |n| from + n))
}
fn line(out: &mut Vec<Line>, label: &str, value: impl Into<String>, color: u32) {
    let (label, value) = (label.into(), value.into());
    out.push(Line {
        label,
        value,
        color,
    });
}
/// Several in one line, as many as fit.
fn listed(out: &mut Vec<Line>, label: &str, all: &[String], color: u32) {
    for (i, part) in all.chunks(4).enumerate() {
        let label = if i == 0 { label } else { "  and" };
        line(out, label, part.join(", "), color);
    }
}
impl Feature for Tooltips {
    fn id(&self) -> &'static str {
        "sky_tooltips"
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let id = t.plain_id().to_string();
        if id.is_empty() {
            return;
        }
        let mut enchants: Vec<(&str, i32)> = t.enchants().collect();
        enchants.sort_unstable();
        if c.on("enchants") && enchants.len() > 1 {
            let names: Vec<String> = enchants.iter().map(|e| name(c, e.0)).collect();
            let cut = told(t, &names);
            let mut kinds: [Vec<String>; 4] = Default::default();
            for ((id, level), name) in enchants.iter().zip(&names) {
                let about = about(c, id);
                let of = |what: &str| about.and_then(|a| a[what].as_i64()).unwrap_or(99) as i32;
                let kind = if id.starts_with("ultimate_") {
                    0
                } else if *level >= of("maxLevel") {
                    1
                } else if *level > of("goodLevel") {
                    2
                } else {
                    3
                };
                kinds[kind].push(format!("{name} {level}"));
            }
            if let Some(cut) = cut {
                c.out.shown.cut.extend(cut);
                let names = ["Ultimate", "Highest", "High", "Enchantments"];
                let colors = [PURPLE, WARN, BLUE, GRAY];
                for i in 0..4 {
                    listed(out, names[i], &kinds[i], colors[i]);
                }
            }
        }
        if !enchants.is_empty() && c.on("missing") {
            let sort = t.sort().trim_start_matches("DUNGEON ").to_string();
            let table = c.facts.table("neu/enchants");
            let have = |e: &str| enchants.iter().any(|h| h.0 == e);
            // Of enchantments that exclude each other, one is enough.
            let pools = table["enchant_pools"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let other = |e: &str| {
                let with = |p: &&Value| p.as_array().is_some_and(|p| p.iter().any(|x| x == e));
                let mut pools = pools.iter().filter(with);
                pools.any(|p| {
                    p.as_array()
                        .is_some_and(|p| p.iter().any(|x| have(x.as_str().unwrap_or(""))))
                })
            };
            let all = table["enchants"][&*sort].as_array().into_iter().flatten();
            let gone: Vec<String> = { all.filter_map(Value::as_str) }
                .filter(|e| !have(e) && !e.starts_with("ultimate_") && !other(e))
                .map(|e| name(c, e))
                .collect();
            if !gone.is_empty() && gone.len() < 25 {
                listed(out, "Missing", &gone, BAD);
            }
        }
        if c.on("quality") {
            let boost = t.number("baseStatBoostPercentage");
            let floor = t.number("item_tier");
            if boost > 0. {
                let color = if boost >= 50. { GOOD } else { WARN };
                let floor = if floor > 0. {
                    format!(", floor {floor:.0}")
                } else {
                    String::new()
                };
                line(out, "Quality", format!("{boost:.0} of 50{floor}"), color);
            }
        }
        let official = c.prices.official.get(&id);
        if c.on("museum") && official.is_some_and(|o| o.museum) {
            let given = c.room("museum").contains_key(&id);
            let (text, color) = if given {
                ("Given", GOOD)
            } else {
                ("Not seen there", GRAY)
            };
            line(out, "Museum", text, color);
        }
        if c.on("dye") {
            let color = t.word("color");
            let parts: Vec<u32> = color.split(':').filter_map(|n| n.parse().ok()).collect();
            if let [r, g, b] = parts[..] {
                let rgb = (r << 16 | g << 8 | b) & 0xff_ffff;
                line(out, "Color", format!("#{rgb:06x}"), rgb);
            }
        }
        if c.on("age") {
            let at = t.number("timestamp") / 1000.;
            if at > 1e9 {
                line(out, "Age", span((c.seen.clock - at).max(0.)), GRAY);
            }
        }
        if c.on("counts") {
            for (field, label) in COUNTS {
                let n = t.number(field);
                if n > 0. {
                    line(out, label, long(n), GRAY);
                }
            }
        }
        if c.on("gems") {
            let mut all = Vec::new();
            crate::value::gems(t, |gem| {
                all.push(text::title(&gem.trim_end_matches("_GEM").to_lowercase()))
            });
            listed(out, "Gemstones", &all, PURPLE);
        }
        if c.on("own") {
            line(out, "Item", &*id, GRAY);
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        // The museum names what someone gave to it.
        let kinds = ["Weapons", "Armor Sets", "Rarities", "Special Items"];
        if menu.title.contains("Museum") || kinds.contains(&&*menu.title) {
            let given: Vec<String> = { menu.all() }
                .filter(|(_, t)| !t.plain_id().is_empty())
                .map(|(_, t)| t.plain_id().to_string())
                .collect();
            for id in given {
                c.room("museum").insert(id, true.into());
            }
        }
    }
}
