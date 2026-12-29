//! Writes on slots what one otherwise reads in the text of the thing.
use super::pre::*;

#[derive(Default)]
pub struct Marks;

/// The setting that wants it, the text, and its color.
fn label(thing: &Thing, menu: &str) -> Option<(&'static str, String, u32)> {
    let id = thing.plain_id();
    let level = |s: &str| (text::level(s) > 0).then(|| text::level(s).to_string());
    if let Some(l) = like(&thing.name, "[Lvl *] *") {
        let tint = if l[0] == "100" || l[0] == "200" {
            GOOD
        } else {
            WHITE
        };
        return Some(("pets", l[0].into(), tint));
    }
    match id {
        "ENCHANTED_BOOK" => {
            let mut all = thing.enchants();
            if let (Some((name, level)), None) = (all.next(), all.next()) {
                let name = name.trim_start_matches("ultimate_");
                let mut words = name.split('_').filter(|w| !matches!(*w, "of" | "the"));
                let first = words.next()?;
                let brief: String = match words.next() {
                    None => first.chars().take(3).collect(),
                    Some(second) => first
                        .chars()
                        .take(1)
                        .chain(second.chars().take(1))
                        .collect(),
                };
                return Some(("books", format!("{}{level}", text::title(&brief)), BLUE));
            }
        }
        "POTION" => {
            let n = thing.number("potion_level");
            return (n > 0.).then(|| ("potions", long(n), WHITE));
        }
        "NEW_YEAR_CAKE" => return Some(("cakes", long(thing.number("new_years_cake")), WHITE)),
        "RANCHERS_BOOTS" => {
            let n = thing.number("ranchers_speed");
            return (n > 0.).then(|| ("boots", long(n), WHITE));
        }
        "RUNE" | "UNIQUE_RUNE" => {
            let all = thing.get("runes").as_object()?;
            return Some(("tiers", all.values().next()?.to_string(), WHITE));
        }
        "PERFECT_HOPPER" | "" => {}
        _ => {
            if let Some((_, tier)) = id.split_once("_GENERATOR_") {
                return Some(("tiers", tier.into(), WHITE));
            }
            if let Some(tier) = id.strip_prefix("MASTER_SKULL_TIER_") {
                return Some(("tiers", tier.into(), WHITE));
            }
            if id.contains("VACUUM")
                && let Some(n) = thing.line("Vacuum Bag: ")
            {
                return Some(("charge", n.split(' ').next()?.into(), GOOD));
            }
            let stars = thing.stars();
            if stars > 0 {
                let color = if stars > 5 { BAD } else { WARN };
                return Some(("stars", stars.to_string(), color));
            }
            let floor = thing.number("item_tier");
            if floor > 0. {
                return Some(("floors", format!("F{floor}"), GRAY));
            }
        }
    }
    if !id.is_empty() || menu.is_empty() {
        return None;
    }
    // Skills, collections, minions and upgrades have their level behind the name.
    let last = thing.name.rsplit(' ').next()?;
    if thing.has("Progress to ") || thing.has("Requires ") || thing.has("Level ") {
        if let Some(l) = thing.lore.first().and_then(|l| like(l, "Level */*")) {
            return Some((
                "menus",
                l[0].into(),
                if l[0] == l[1] { GOOD } else { WHITE },
            ));
        }
        return Some(("menus", level(last)?, WHITE));
    }
    None
}
/// How full it is, from 0 to 1.
fn charge(thing: &Thing) -> Option<f64> {
    let line = ["Fuel: ", "Charge: ", "Uses: "]
        .iter()
        .find_map(|n| thing.line(n));
    let [now, most] = text::pair(line?)?;
    (most > 0.).then(|| now / most)
}
impl Feature for Marks {
    fn id(&self) -> &'static str {
        "sky_marks"
    }
    fn tick(&mut self, c: &mut Ctx) {
        let seen = c.seen;
        for (at, thing) in seen.bag.iter().enumerate() {
            if let Some(thing) = thing {
                let at = if at < 36 { at } else { 560 + at - 36 };
                mark(c, at, thing, "");
            }
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        for (i, thing) in menu.all() {
            mark(c, MENU + i, thing, &menu.title);
            let done = [
                "Selected!",
                "SELECTED",
                "UNLOCKED",
                "Equipped",
                "Click to despawn!",
                "Currently selected!",
            ];
            let last = thing.lore.iter().rev().take(3);
            if c.on("chosen") && last.clone().any(|l| done.iter().any(|d| l.trim() == *d)) {
                c.paint(MENU + i, 0x208020);
            }
            // Accessories, museum pieces, minions and rabbits that are missing are gray dye.
            let missing =
                thing.kind == "gray_dye" || thing.has("Missing") || thing.has("Not found");
            if c.on("missing") && missing {
                c.paint(MENU + i, 0x802020);
            }
            if c.on("menus")
                && menu.title.ends_with("Sack")
                && let Some(l) = thing.line("Stored: ")
            {
                let full = text::part(l).is_some_and(|p| p >= 0.99);
                if full {
                    c.paint(MENU + i, 0x806010);
                }
            }
        }
    }
}
fn mark(c: &mut Ctx, at: usize, thing: &Thing, menu: &str) {
    if let Some((setting, text, color)) = label(thing, menu).filter(|l| c.on(l.0)) {
        let slot = c.slot(at);
        (slot.text, slot.color) = (text, color);
    }
    if c.on("back")
        && !thing.plain_id().is_empty()
        && let Some(r) = thing.rarity()
    {
        let strong = (c.num("strong") * 2.55) as u32;
        let slot = c.slot(at);
        if slot.back == 0 {
            slot.back = strong << 24 | TINTS[r];
        }
    }
    if c.on("charge")
        && let Some(part) = charge(thing)
    {
        c.slot(at).low = format!("{:.0}%", part * 100.);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_say_what_is_in_them() {
        let of = |name: &str, data: Value, lore: &[&str]| {
            let lore = lore.iter().map(|l| l.to_string()).collect();
            let thing = Thing {
                name: name.into(),
                data,
                lore,
                ..Thing::default()
            };
            label(&thing, "Menu").map(|l| (l.0, l.1))
        };
        let some = |a, b: &str| Some((a, b.to_string()));
        assert_eq!(
            of("[Lvl 87] Bee", json!({"id": "PET"}), &[]),
            some("pets", "87")
        );
        let book = json!({"id": "ENCHANTED_BOOK", "enchantments": {"ultimate_wise": 5}});
        assert_eq!(of("Enchanted Book", book, &[]), some("books", "Wis5"));
        let book = json!({"id": "ENCHANTED_BOOK", "enchantments": {"giant_killer": 6}});
        assert_eq!(of("Enchanted Book", book, &[]), some("books", "Gk6"));
        assert_eq!(
            of("Coal Minion", json!({"id": "COAL_GENERATOR_11"}), &[]),
            some("tiers", "11")
        );
        assert_eq!(
            of("Mining XXIV", json!({}), &["Progress to Level XXV: 1%"]),
            some("menus", "24")
        );
        assert_eq!(
            of("Titanium Drill", json!({"id": "TITANIUM_DRILL_1"}), &[]),
            None
        );
    }
}
