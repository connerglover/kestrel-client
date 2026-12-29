//! What there is to know about pets.
use super::pre::*;

#[derive(Default)]
pub struct Pet;
/// How much experience a pet of this rarity needs from level 1 to its last, and that level.
fn whole(c: &Ctx, kind: &str, rarity: usize) -> Option<(f64, i32)> {
    let table = c.facts.table("neu/pets");
    let own = &table["custom_pet_leveling"][kind];
    let steps = table["pet_levels"].as_array()?;
    let name = crate::thing::RARITIES.get(rarity)?.replace(' ', "_");
    let from = own["rarity_offset"][&name]
        .as_u64()
        .or(table["pet_rarity_offset"][&name].as_u64())? as usize;
    let more = own["pet_levels"].as_array().filter(|_| own["type"] == 1);
    let most = own["max_level"].as_i64().unwrap_or(100) as i32;
    let sum: f64 = steps
        .iter()
        .skip(from)
        .take(99)
        .filter_map(Value::as_f64)
        .sum();
    let more: f64 = more.into_iter().flatten().filter_map(Value::as_f64).sum();
    Some((sum + more, most))
}
impl Feature for Pet {
    fn id(&self) -> &'static str {
        "sky_pet"
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if let Some(l) = like(text, "Your * leveled up to level *!")
            && let Some(level) = text::num(l[1])
            && (level == 100. || level == 200.)
            && c.on("full")
        {
            c.alert(format!("{} is level {level}", l[0]), GOOD);
        }
    }
    fn tick(&mut self, c: &mut Ctx) {
        // The pet that belongs to what the player does right now.
        let seen = c.seen;
        if !c.on("wrong") || seen.sky.pet.str().is_empty() {
            return;
        }
        let good = if seen.sky.contest_on != 0 && seen.island() == "Garden" {
            &[
                "Elephant",
                "Mooshroom Cow",
                "Rose Dragon",
                "Mosquito",
                "Bee",
                "Pig",
                "Rabbit",
                "Hedgehog",
                "Slug",
            ][..]
        } else if seen
            .beings
            .iter()
            .any(|b| b.kind == "fishing_bobber" && b.name == seen.me.name)
        {
            &[
                "Flying Fish",
                "Dolphin",
                "Megalodon",
                "Squid",
                "Blue Whale",
                "Ammonite",
                "Baby Yeti",
                "Reindeer",
                "Penguin",
                "Hermit Crab",
                "Spinosaurus",
                "Tiger",
                "Scatha",
                "Bal",
            ][..]
        } else {
            return;
        };
        if !good.iter().any(|g| seen.sky.pet.str().contains(g)) {
            let text = format!("Your pet is {}", seen.sky.pet.str());
            if c.once("wrong pet", 600.) {
                c.alert(text, WARN);
            }
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let Some(pet) = t.pet() else {
            return;
        };
        let mut line = |label: &str, value: String| {
            out.push(Line {
                label: label.into(),
                value,
                color: PURPLE,
            })
        };
        if pet.candy > 0 && c.on("candy") && !t.has("Pet Candy Used") {
            line("Pet candy used", format!("{}/10", pet.candy));
        }
        let Some((all, most)) = whole(c, &pet.kind, pet.rarity).filter(|_| c.on("cost")) else {
            return;
        };
        if pet.xp < all {
            line(
                &format!("To level {most}"),
                format!("{} exp", short(all - pet.xp)),
            );
        }
        // Someone else sells a pet for more once it has its last level.
        let sales = c.prices.sales.iter().filter(|s| s.id == t.id());
        let low = |from: i32, to: i32| {
            let fits = sales
                .clone()
                .filter(|s| (from..=to).contains(&s.level))
                .map(|s| s.price);
            fits.min_by(f64::total_cmp)
        };
        if let (Some(young), Some(old)) = (low(1, 20), low(most, most)) {
            line("Worth more at the end", short(old - young));
            line("For a million exp", short((old - young) / (all / 1e6)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn a_pet_tells_how_far_it_is() {
        let mut t = Try::new(&["sky_pet"]);
        t.table("neu/pets", json!({"pet_rarity_offset": {"LEGENDARY": 1}, "pet_levels": [5, 100, 200], "custom_pet_leveling": {}}));
        let info = json!({"type": "GRIFFIN", "tier": "LEGENDARY", "exp": 50, "candyUsed": 2});
        let pet = thing(
            "[Lvl 1] Griffin",
            json!({"id": "PET", "petInfo": info}),
            &[],
        );
        let tip = t.sky.tip(&pet, &crate::Nowhere);
        let tip: Vec<_> = tip
            .iter()
            .map(|l| format!("{}: {}", l.label, l.value))
            .collect();
        assert_eq!(tip, ["Pet candy used: 2/10", "To level 100: 250 exp"]);
    }
}
