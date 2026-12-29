//! An item with what SkyBlock writes on it.
use crate::text;
use serde_json::Value;

/// From common up, as the last line of an item says it.
pub const RARITIES: [&str; 10] = [
    "COMMON",
    "UNCOMMON",
    "RARE",
    "EPIC",
    "LEGENDARY",
    "MYTHIC",
    "DIVINE",
    "SPECIAL",
    "VERY SPECIAL",
    "ULTIMATE",
];
pub const TINTS: [u32; 10] = [
    0xffffff, 0x55ff55, 0x5555ff, 0xaa00aa, 0xffaa00, 0xff55ff, 0x55ffff, 0xff5555, 0xff5555,
    0xaa0000,
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// The game's own name of it without `minecraft:`.
    pub kind: String,
    /// Both without colors.
    pub name: String,
    pub lore: Vec<String>,
    pub count: i32,
    /// What the server keeps on it.
    pub data: Value,
    /// The picture of a head, as the server sends it.
    pub skin: String,
    pub shines: bool,
}
impl Thing {
    /// Older items have it one level deeper.
    pub fn get(&self, name: &str) -> &Value {
        match &self.data["ExtraAttributes"] {
            Value::Null => &self.data[name],
            deeper => &deeper[name],
        }
    }
    pub fn word(&self, name: &str) -> &str {
        self.get(name).as_str().unwrap_or("")
    }
    pub fn number(&self, name: &str) -> f64 {
        let one = self.get(name);
        one.as_f64()
            .or_else(|| Some(one.as_bool()?.into()))
            .unwrap_or(0.)
    }
    /// The name SkyBlock itself has for it, such as HYPERION, or empty.
    pub fn plain_id(&self) -> &str {
        self.word("id")
    }
    /// The same, with the level of what only differs by that: `SHARPNESS;7`, `GRIFFIN;4`.
    pub fn id(&self) -> String {
        let id = self.plain_id();
        let only = |name: &str| {
            let all = self.get(name).as_object().filter(|a| a.len() == 1)?;
            let (name, level) = all.iter().next()?;
            Some((name.to_uppercase(), level.as_i64()?))
        };
        match id {
            "ENCHANTED_BOOK" => only("enchantments").map(|(n, l)| format!("{n};{l}")),
            "RUNE" | "UNIQUE_RUNE" => only("runes").map(|(n, l)| format!("{n}_RUNE;{l}")),
            "PET" => self.pet().map(|p| format!("{};{}", p.kind, p.rarity)),
            "ATTRIBUTE_SHARD" => {
                only("attributes").map(|(n, l)| format!("ATTRIBUTE_SHARD_{n};{l}"))
            }
            _ => None,
        }
        .unwrap_or_else(|| id.replace(':', "-"))
    }
    /// Every single item that isn't stacked has its own.
    pub fn uuid(&self) -> &str {
        self.word("uuid")
    }
    pub fn pet(&self) -> Option<Pet> {
        let info = self.get("petInfo");
        let read;
        let info = match info.as_str() {
            Some(text) => {
                read = serde_json::from_str::<Value>(text).ok()?;
                &read
            }
            None => info,
        };
        let tier = info["tier"].as_str()?;
        Some(Pet {
            kind: info["type"].as_str()?.into(),
            rarity: RARITIES.iter().position(|r| *r == tier)?,
            xp: info["exp"].as_f64().unwrap_or(0.),
            candy: info["candyUsed"].as_i64().unwrap_or(0) as i32,
            holds: info["heldItem"].as_str().unwrap_or("").into(),
            level: text::like(&self.name, "[Lvl *] *").map_or(0, |l| text::level(l[0])),
        })
    }
    pub fn enchants(&self) -> impl Iterator<Item = (&str, i32)> {
        let all = self.get("enchantments").as_object().into_iter().flatten();
        all.map(|(name, level)| (&**name, level.as_i64().unwrap_or(0) as i32))
    }
    /// Which of `RARITIES` its last line names.
    pub fn rarity(&self) -> Option<usize> {
        let line = self.lore.iter().rev().take(4).find_map(|l| {
            // What was made rarer has a sign at either end.
            let line = l
                .trim()
                .trim_start_matches(|c: char| !c.is_ascii_uppercase());
            let line = line.strip_prefix("a ").unwrap_or(line);
            let line = line.strip_prefix("SHINY ").unwrap_or(line);
            // UNCOMMON begins with none of the others, and VERY SPECIAL is no SPECIAL.
            RARITIES.iter().position(|r| {
                line.strip_prefix(r)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
            })
        });
        line.or_else(|| self.pet().map(|p| p.rarity))
    }
    /// What kind of item its last line says it is, such as SWORD or DUNGEON HELMET.
    pub fn sort(&self) -> &str {
        let Some(line) = self.rarity().and_then(|r| {
            let name = RARITIES[r];
            self.lore
                .iter()
                .rev()
                .find_map(|l| Some(l.split_once(name)?.1))
        }) else {
            return "";
        };
        line.trim_matches(|c: char| !c.is_ascii_uppercase())
    }
    pub fn has(&self, part: &str) -> bool {
        self.lore.iter().any(|l| l.contains(part))
    }
    /// What follows `name` in one of its lines.
    pub fn line(&self, name: &str) -> Option<&str> {
        self.lore
            .iter()
            .find_map(|l| Some(l.trim().strip_prefix(name)?.trim()))
    }
    pub fn stars(&self) -> i32 {
        (self.number("upgrade_level") as i32).max(self.number("dungeon_item_level") as i32)
    }
    /// It would hurt to lose it.
    pub fn dear(&self) -> bool {
        self.number("rarity_upgrades") > 0. || self.stars() > 0 || self.enchants().count() > 3
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pet {
    pub kind: String,
    pub rarity: usize,
    pub xp: f64,
    pub candy: i32,
    pub holds: String,
    pub level: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thing(data: Value, lore: &[&str]) -> Thing {
        Thing {
            data,
            lore: lore.iter().map(|l| l.to_string()).collect(),
            ..Thing::default()
        }
    }

    #[test]
    fn items_have_one_name_for_each_price() {
        let id = |data: Value| thing(data, &[]).id();
        assert_eq!(id(json!({"id": "HYPERION"})), "HYPERION");
        assert_eq!(
            id(json!({"ExtraAttributes": {"id": "ASPECT_OF_THE_END"}})),
            "ASPECT_OF_THE_END"
        );
        let book = json!({"id": "ENCHANTED_BOOK", "enchantments": {"ultimate_wise": 5}});
        assert_eq!(id(book), "ULTIMATE_WISE;5");
        let two = json!({"id": "ENCHANTED_BOOK", "enchantments": {"a": 5, "b": 1}});
        assert_eq!(id(two), "ENCHANTED_BOOK");
        let info = r#"{"type": "GRIFFIN", "tier": "LEGENDARY", "exp": 12.5, "candyUsed": 1}"#;
        let pet = Thing {
            name: "[Lvl 87] Griffin".into(),
            ..thing(json!({"id": "PET", "petInfo": info}), &[])
        };
        assert_eq!(
            (pet.id(), pet.pet().unwrap().level),
            ("GRIFFIN;4".into(), 87)
        );
        assert_eq!(
            id(json!({"id": "RUNE", "runes": {"LAVA": 3}})),
            "LAVA_RUNE;3"
        );
        assert_eq!(Thing::default().id(), "");
    }

    #[test]
    fn the_last_line_says_how_rare_it_is() {
        let of = |line: &str| {
            let one = thing(Value::Null, &["Damage: +1", line]);
            (one.rarity(), one.sort().to_string())
        };
        assert_eq!(
            of("LEGENDARY DUNGEON SWORD"),
            (Some(4), "DUNGEON SWORD".into())
        );
        assert_eq!(of("UNCOMMON"), (Some(1), String::new()));
        assert_eq!(of("a MYTHIC BOW a"), (Some(5), "BOW".into()));
        assert_eq!(of("VERY SPECIAL HATCESSORY").0, Some(8));
        assert_eq!(of("Click to view!"), (None, String::new()));
    }
}
