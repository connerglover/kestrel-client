//! Plugins know items and effects by the numbers that Minecraft 1.8.9 gave them. This game has
//! names, so the ones that plugins look for get their old number and the rest one of their own.
use std::collections::HashMap;

/// By the name of today. More than one may have the same number, and the first is its usual one.
const ITEMS: &[(&str, i32)] = &[
    ("bow", 261),
    ("arrow", 262),
    ("spectral_arrow", 262),
    ("tipped_arrow", 262),
    ("diamond", 264),
    ("iron_ingot", 265),
    ("gold_ingot", 266),
    ("mushroom_stew", 282),
    ("golden_apple", 322),
    ("enchanted_golden_apple", 322),
    ("water_bucket", 326),
    ("lava_bucket", 327),
    ("snowball", 332),
    ("egg", 344),
    ("fishing_rod", 346),
    ("ender_pearl", 368),
    ("potion", 373),
    ("splash_potion", 373),
    ("lingering_potion", 373),
    ("glass_bottle", 374),
    ("experience_bottle", 384),
    ("fire_charge", 385),
    ("emerald", 388),
];
/// Beyond every number that 1.8.9 has.
const OWN: i32 = 10_000;

const EFFECTS: &[&str] = &[
    "speed",
    "slowness",
    "haste",
    "mining_fatigue",
    "strength",
    "instant_health",
    "instant_damage",
    "jump_boost",
    "nausea",
    "regeneration",
    "resistance",
    "fire_resistance",
    "water_breathing",
    "invisibility",
    "blindness",
    "night_vision",
    "hunger",
    "weakness",
    "poison",
    "wither",
    "health_boost",
    "absorption",
    "saturation",
];

/// The numbers given so far. They stay the same until the game ends.
#[derive(Default)]
pub struct Names {
    numbers: HashMap<String, (i32, i32)>,
    names: Vec<String>,
    effects: Vec<String>,
}
impl Names {
    /// The number and kind of an item, and zeros for none.
    pub fn item(&mut self, name: &str) -> (i32, i32) {
        if name.is_empty() || name == "minecraft:air" {
            return (0, 0);
        }
        if let Some(known) = self.numbers.get(name) {
            return *known;
        }
        let short = name.strip_prefix("minecraft:").unwrap_or(name);
        let known = ITEMS.iter().position(|i| i.0 == short).map(|at| {
            let id = ITEMS[at].1;
            let kind = ITEMS[..at].iter().filter(|i| i.1 == id).count();
            (id, kind as i32)
        });
        let new = known.unwrap_or_else(|| {
            self.names.push(name.into());
            (OWN + self.names.len() as i32 - 1, 0)
        });
        self.numbers.insert(name.into(), new);
        new
    }
    pub fn item_name(&self, id: i32, kind: i32) -> Option<String> {
        if id >= OWN {
            return self.names.get((id - OWN) as usize).cloned();
        }
        let mut same = ITEMS.iter().filter(|i| i.1 == id);
        let one = same.clone().nth(kind.max(0) as usize).or(same.next())?;
        Some(format!("minecraft:{}", one.0))
    }
    pub fn effect(&mut self, name: &str) -> i32 {
        if let Some(at) = EFFECTS.iter().position(|e| *e == name) {
            return at as i32 + 1;
        }
        let at = self.effects.iter().position(|e| e == name);
        let at = at.unwrap_or_else(|| {
            self.effects.push(name.into());
            self.effects.len() - 1
        });
        (EFFECTS.len() + at) as i32 + 1
    }
    pub fn effect_name(&self, id: i32) -> Option<String> {
        let at = usize::try_from(id - 1).ok()?;
        match EFFECTS.get(at) {
            Some(name) => Some((*name).into()),
            None => self.effects.get(at - EFFECTS.len()).cloned(),
        }
    }
}

/// How much armor a piece gives, and what it is made of the way themes call that.
pub fn armor(name: &str) -> Option<(usize, &'static str)> {
    let short = name.strip_prefix("minecraft:")?;
    if short == "turtle_helmet" {
        return Some((2, "iron"));
    }
    let (made, part) = short.rsplit_once('_')?;
    let part = ["helmet", "chestplate", "leggings", "boots"]
        .iter()
        .position(|p| *p == part)?;
    let (made, points) = match made {
        "leather" => ("leather", [1, 3, 2, 1]),
        "golden" => ("gold", [2, 5, 3, 1]),
        "copper" => ("copper", [2, 4, 3, 1]),
        "chainmail" => ("chain", [2, 5, 4, 1]),
        "iron" => ("iron", [2, 6, 5, 2]),
        "diamond" => ("diamond", [3, 8, 6, 3]),
        "netherite" => ("netherite", [3, 8, 6, 3]),
        _ => return None,
    };
    Some((points[part], made))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_effects_come_back_by_their_numbers() {
        let mut names = Names::default();
        assert_eq!(names.item(""), (0, 0));
        assert_eq!(names.item("minecraft:bow"), (261, 0));
        for name in ["bow", "splash_potion", "potion", "stone", "mace", "stone"] {
            let name = format!("minecraft:{name}");
            let (id, kind) = names.item(&name);
            assert_eq!(names.item_name(id, kind), Some(name));
        }
        assert_ne!(names.item("minecraft:stone"), names.item("minecraft:mace"));
        assert_eq!(names.effect("poison"), 19);
        for name in ["speed", "saturation", "wind_charged", "darkness"] {
            let id = names.effect(name);
            assert_eq!(names.effect_name(id).as_deref(), Some(name));
        }
        assert_eq!(names.effect_name(0), None);
        assert_eq!(names.item_name(1, 0), None);
    }
}
