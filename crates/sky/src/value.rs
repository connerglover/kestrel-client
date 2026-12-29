//! What an item is worth with everything that was put into it.
use crate::{
    facts::{Facts, Way},
    prices::Prices,
    text::{roman, title},
    thing::Thing,
};
use serde_json::Value;

/// The parts of an item's value, the item itself first.
pub fn parts(thing: &Thing, facts: &Facts, prices: &Prices) -> Vec<(String, f64)> {
    let mut all: Vec<(String, f64)> = Vec::new();
    let plain = thing.plain_id();
    if plain.is_empty() {
        return all;
    }
    let id = thing.id();
    // What was bought at the start is mostly gone, but its price tells.
    let own = prices.worth(&id).or_else(|| made(&id, facts, prices));
    all.push((facts.name(&id), own.unwrap_or(0.)));
    let mut add = |name: String, id: &str, n: f64| {
        if n > 0.
            && let Some(one) = prices.worth(id)
        {
            all.push((name, one * n));
        }
    };
    if let Some(pet) = thing.pet() {
        if !pet.holds.is_empty() {
            add(facts.name(&pet.holds), &pet.holds, 1.);
        }
        return all;
    }
    let book = plain == "ENCHANTED_BOOK";
    for (name, level) in thing.enchants() {
        if book && thing.enchants().count() == 1 {
            break;
        }
        // Efficiency above 5 comes from silexes, and what comes with time costs nothing.
        if name == "efficiency" && level > 5 {
            add(
                "Silex".into(),
                "SIL_EX",
                f64::from(level - 5 - i32::from(plain == "STONK_PICKAXE")),
            );
            continue;
        }
        let up = name.to_uppercase();
        let one = |level: i32| {
            prices
                .worth(&format!("{up};{level}"))
                .map(|_| format!("{up};{level}"))
        };
        let made = one(level).map(|id| (id, 1.)).or_else(|| {
            // Two books make the next one.
            (1..level)
                .rev()
                .find_map(|l| Some((one(l)?, f64::from(1 << (level - l).min(12)))))
        });
        let grows = [
            "compact",
            "cultivating",
            "champion",
            "expertise",
            "hecatomb",
            "toxophilite",
        ];
        let made = if grows.contains(&name) {
            one(1).map(|id| (id, 1.))
        } else {
            made
        };
        if let Some((id, n)) = made {
            add(
                format!(
                    "{} {}",
                    title(name.trim_start_matches("ultimate_")),
                    roman(level)
                ),
                &id,
                n,
            );
        }
    }
    let n = |name: &str| thing.number(name);
    add(
        "Recombobulator".into(),
        "RECOMBOBULATOR_3000",
        n("rarity_upgrades"),
    );
    let hot = n("hot_potato_count");
    add("Hot potato books".into(), "HOT_POTATO_BOOK", hot.min(10.));
    add(
        "Fuming potato books".into(),
        "FUMING_POTATO_BOOK",
        hot - 10.,
    );
    for (tag, id) in [
        ("art_of_war_count", "THE_ART_OF_WAR"),
        ("artOfPeaceApplied", "THE_ART_OF_PEACE"),
        ("farming_for_dummies_count", "FARMING_FOR_DUMMIES"),
        ("polarvoid", "POLARVOID_BOOK"),
        ("tuned_transmission", "TRANSMISSION_TUNER"),
        ("mana_disintegrator_count", "MANA_DISINTEGRATOR"),
        ("jalapeno_count", "JALAPENO_BOOK"),
        ("bookworm_books", "BOOKWORM_BOOK"),
        ("wood_singularity_count", "WOOD_SINGULARITY"),
        ("stats_book", "BOOK_OF_STATS"),
        ("ethermerge", "ETHERWARP_CONDUIT"),
        ("divan_powder_coating", "DIVAN_POWDER_COATING"),
    ] {
        let many = if tag == "stats_book" {
            n(tag).min(1.)
        } else {
            n(tag)
        };
        add(facts.name(id), id, many);
    }
    for tag in [
        "dye_item",
        "skin",
        "drill_part_engine",
        "drill_part_fuel_tank",
        "drill_part_upgrade_module",
        "power_ability_scroll",
        "line.part",
        "hook.part",
        "sinker.part",
    ] {
        let id = match tag.split_once('.') {
            Some((name, part)) => thing.get(name)[part].as_str().unwrap_or(""),
            None => thing.word(tag),
        };
        if !id.is_empty() {
            add(facts.name(&id.to_uppercase()), &id.to_uppercase(), 1.);
        }
    }
    let enrich = thing.word("talisman_enrichment");
    if !enrich.is_empty() {
        add(
            "Enrichment".into(),
            &format!("TALISMAN_ENRICHMENT_{}", enrich.to_uppercase()),
            1.,
        );
    }
    for id in thing
        .get("ability_scroll")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        add(facts.name(id), id, 1.);
    }
    if plain != "RUNE" {
        for (rune, level) in thing.get("runes").as_object().into_iter().flatten() {
            add(
                format!("{} rune", title(rune)),
                &format!("{rune}_RUNE;{level}"),
                1.,
            );
        }
    }
    let reforge = thing.word("modifier");
    if !reforge.is_empty() {
        let stones = facts.table("neu/reforgestones").as_object();
        let stone = stones.into_iter().flatten().find(|(_, s)| {
            let named = s["reforgeName"]
                .as_str()
                .unwrap_or("")
                .to_lowercase()
                .replace(['\'', ' '], "_");
            s["nbtModifier"].as_str() == Some(reforge) || named == reforge
        });
        if let Some((id, _)) = stone {
            add(facts.name(id), id, 1.);
        }
    }
    gems(thing, |id| add(facts.name(id), id, 1.));
    let stars = thing.stars();
    let costs = &facts.table("neu/essencecosts")[plain];
    let kind = costs["type"].as_str().unwrap_or("").to_uppercase();
    let essence: f64 = (1..=stars.min(15))
        .filter_map(|s| costs[s.to_string()].as_f64())
        .sum();
    add(
        "Essence for stars".into(),
        &format!("ESSENCE_{kind}"),
        essence,
    );
    if costs["6"].is_null() {
        let names = ["FIRST", "SECOND", "THIRD", "FOURTH", "FIFTH"];
        for name in names.iter().take((stars - 5).max(0) as usize) {
            let id = format!("{name}_MASTER_STAR");
            add(facts.name(&id), &id, 1.);
        }
    }
    all[1..].sort_by(|a, b| b.1.total_cmp(&a.1));
    all
}
pub fn whole(thing: &Thing, facts: &Facts, prices: &Prices) -> f64 {
    let all = parts(thing, facts, prices);
    let one: f64 = all.iter().map(|p| p.1).sum();
    one * f64::from(thing.count.max(1))
}
/// Every gemstone in it, such as PERFECT_JASPER_GEM.
pub fn gems(thing: &Thing, mut each: impl FnMut(&str)) {
    let all = thing.get("gems");
    for (slot, gem) in all.as_object().into_iter().flatten() {
        let Some(quality) = gem.as_str().or_else(|| gem["quality"].as_str()) else {
            continue;
        };
        if slot.ends_with("_gem") || !quality.chars().all(|c| c.is_ascii_uppercase()) {
            continue;
        }
        // A slot for several kinds has the kind next to it.
        let kind = all[format!("{slot}_gem")].as_str();
        let kind = kind.unwrap_or_else(|| slot.split('_').next().unwrap_or(""));
        each(&format!("{quality}_{kind}_GEM"));
    }
}
/// What it costs to make one of it, buying or making each part, whichever is cheaper.
pub fn made(id: &str, facts: &Facts, prices: &Prices) -> Option<f64> {
    fn one(id: &str, facts: &Facts, prices: &Prices, deep: u8) -> Option<f64> {
        let ways = &facts.item(id)?.ways;
        let real = ways
            .iter()
            .filter(|w| matches!(w.way, Way::Craft | Way::Forge | Way::Shop));
        let costs = real.filter_map(|w| {
            let mut sum = w.coins;
            for (id, n) in &w.needs {
                let buy = prices.cost(id);
                let make = if deep < 5 {
                    one(id, facts, prices, deep + 1)
                } else {
                    None
                };
                let one = match (buy, make) {
                    (Some(a), Some(b)) => a.min(b),
                    (a, b) => a.or(b)?,
                };
                sum += one * n;
            }
            (sum > 0.).then(|| sum / w.count.max(1.))
        });
        costs.min_by(f64::total_cmp)
    }
    one(id, facts, prices, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn everything_put_into_an_item_counts() {
        let mut prices = Prices::default();
        for (id, price) in [
            ("HYPERION", 1e9),
            ("RECOMBOBULATOR_3000", 6e6),
            ("HOT_POTATO_BOOK", 1e5),
            ("FUMING_POTATO_BOOK", 1e6),
            ("SHARPNESS;5", 2e4),
            ("PERFECT_SAPPHIRE_GEM", 1e7),
            ("ESSENCE_WITHER", 3e3),
            ("FIRST_MASTER_STAR", 1e7),
        ] {
            prices.lows.insert(id.into(), price);
        }
        let mut facts = Facts::default();
        let costs = json!({"HYPERION": {"type": "Wither", "1": 100, "2": 200}});
        facts.tables.insert("neu/essencecosts".into(), costs);
        let data = json!({
            "id": "HYPERION", "rarity_upgrades": 1, "hot_potato_count": 12,
            "enchantments": {"sharpness": 7}, "upgrade_level": 6,
            "gems": {"COMBAT_0": {"quality": "PERFECT", "uuid": "a"}, "COMBAT_0_gem": "SAPPHIRE",
                "unlocked_slots": ["COMBAT_0"]},
        });
        let thing = Thing {
            data,
            count: 1,
            ..Thing::default()
        };
        let sum = 1e9 + 6e6 + 1e6 + 2e6 + 4. * 2e4 + 1e7 + 300. * 3e3 + 1e7;
        assert_eq!(whole(&thing, &facts, &prices), sum);
        assert_eq!(
            parts(&thing, &facts, &prices)[0],
            ("Hyperion".to_string(), 1e9)
        );
    }
}

/// A number from the collections' own small language: `(pow (+ level 2) 3)`.
pub fn lisp(text: &str, level: f64) -> Option<f64> {
    let spaced = text.replace('(', " ( ").replace(')', " ) ");
    let mut words = spaced.split_whitespace();
    fn one(words: &mut std::str::SplitWhitespace, level: f64) -> Option<f64> {
        let word = words.next()?;
        if word != "(" {
            return if word.starts_with("level") {
                Some(level)
            } else {
                word.parse().ok()
            };
        }
        let what = words.next()?;
        let mut all = Vec::new();
        loop {
            let mut ahead = words.clone();
            if ahead.next()? == ")" {
                *words = ahead;
                break;
            }
            all.push(one(words, level)?);
        }
        let first = *all.first()?;
        let rest = all[1..].iter().copied();
        Some(match what {
            "+" => rest.fold(first, |a, b| a + b),
            "-" => rest.fold(first, |a, b| a - b),
            "*" => rest.fold(first, |a, b| a * b),
            "/" => rest.fold(first, |a, b| a / b),
            "pow" => first.powf(*all.get(1)?),
            "floor" => first.floor(),
            "round" => first.round(),
            "ceil" => first.ceil(),
            "min" => rest.fold(first, f64::min),
            "max" => rest.fold(first, f64::max),
            "round-decimals" | "id" => first,
            _ => return None,
        })
    }
    one(&mut words, level)
}
#[cfg(test)]
#[test]
fn costs_are_written_as_small_programs() {
    assert_eq!(lisp("(pow (+ level 2) 3)", 1.), Some(27.));
    assert_eq!(lisp("(floor (* 2.5 level))", 3.), Some(7.));
    assert_eq!(lisp("(what level)", 3.), None);
}
