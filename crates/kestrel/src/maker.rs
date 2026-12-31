//! The layers of a new flat world. Its preset code is what the player shares and pastes: today's
//! `layers;biome`, and the one from Minecraft 1.8.9 that Sparrow's presets are written in.
use kestrel_seam::Flat;
use serde_json::{Value, json};

/// As many as the menu speaks of.
const HIGHEST: i32 = 256;
/// What a new layer can be made of.
const BLOCKS: [&str; 25] = [
    "grass_block",
    "dirt",
    "stone",
    "cobblestone",
    "bedrock",
    "sand",
    "sandstone",
    "gravel",
    "clay",
    "oak_planks",
    "oak_log",
    "bricks",
    "stone_bricks",
    "quartz_block",
    "glass",
    "white_wool",
    "snow_block",
    "ice",
    "water",
    "lava",
    "obsidian",
    "netherrack",
    "soul_sand",
    "glowstone",
    "end_stone",
];
/// Blocks that had another name in 1.8.9.
const OLD: [(&str, &str); 14] = [
    ("grass", "grass_block"),
    ("snow", "snow_block"),
    ("snow_layer", "snow"),
    ("planks", "oak_planks"),
    ("log", "oak_log"),
    ("brick_block", "bricks"),
    ("stonebrick", "stone_bricks"),
    ("wool", "white_wool"),
    ("hardened_clay", "terracotta"),
    ("flowing_water", "water"),
    ("flowing_lava", "lava"),
    ("noteblock", "note_block"),
    ("lit_pumpkin", "jack_o_lantern"),
    ("melon_block", "melon"),
];
/// And its biomes by number.
const BIOMES: [(&str, &str); 17] = [
    ("0", "ocean"),
    ("1", "plains"),
    ("2", "desert"),
    ("3", "windswept_hills"),
    ("4", "forest"),
    ("5", "taiga"),
    ("6", "swamp"),
    ("7", "river"),
    ("12", "snowy_plains"),
    ("14", "mushroom_fields"),
    ("16", "beach"),
    ("21", "jungle"),
    ("24", "deep_ocean"),
    ("27", "birch_forest"),
    ("29", "dark_forest"),
    ("35", "savanna"),
    ("37", "badlands"),
];
/// What a code calls the places, and what the game does.
const PLACES: [(&str, &[&str]); 5] = [
    ("village", &["villages"]),
    ("stronghold", &["strongholds"]),
    ("mineshaft", &["mineshafts"]),
    ("oceanmonument", &["ocean_monuments"]),
    (
        "biome_1",
        &["desert_pyramids", "jungle_temples", "swamp_huts", "igloos"],
    ),
];

fn whole(name: &str) -> String {
    if name.contains(':') {
        name.into()
    } else {
        format!("minecraft:{name}")
    }
}

pub struct Maker {
    /// The lowest first: how many, and of what.
    layers: Vec<(i32, String)>,
    biome: String,
    places: String,
}
impl Maker {
    pub fn read(code: &str) -> Self {
        let mut parts = code.trim().split(';').peekable();
        let old = parts.next_if(|p| p.trim().parse::<i32>().is_ok()).is_some();
        let mut room = HIGHEST;
        let layers = parts.next().unwrap_or_default().split(',');
        let layers = layers.filter_map(|layer| {
            let (count, name) = layer.trim().split_once('*').unwrap_or(("1", layer.trim()));
            let count = count.trim().parse::<i32>().ok()?.min(room);
            let short = name.trim().trim_start_matches("minecraft:");
            // 1.8.9 could add the kind of a block as a number.
            let short = match short.rsplit_once(':') {
                Some((block, kind)) if old && kind.parse::<i32>().is_ok() => block,
                _ => short,
            };
            if count < 1 || short.is_empty() {
                return None;
            }
            room -= count;
            let new = OLD.iter().find(|o| old && o.0 == short);
            Some((count, whole(new.map_or(short, |o| o.1))))
        });
        let layers = layers.collect();
        let biome = parts.next().unwrap_or_default().trim();
        let new = BIOMES.iter().find(|b| b.0 == biome);
        let number = biome.is_empty() || biome.parse::<i32>().is_ok();
        let biome = new.map_or(if number { "plains" } else { biome }, |b| b.1);
        Self {
            layers,
            biome: whole(biome),
            places: { parts.next() }.map_or_else(|| "village,stronghold".into(), Into::into),
        }
    }
    fn code(&self) -> String {
        let layers = self.layers.iter().map(|(count, block)| match count {
            1 => block.clone(),
            _ => format!("{count}*{block}"),
        });
        let layers: Vec<_> = layers.collect();
        format!("{};{};{}", layers.join(","), self.biome, self.places)
    }
    pub fn flat(self) -> Flat {
        // A place could have its own numbers in brackets.
        let has = |what: &str| {
            let mut all = self.places.split(',');
            all.any(|p| p.split('(').next().is_some_and(|p| p.trim() == what))
        };
        let places = PLACES.iter().filter(|p| has(p.0)).flat_map(|p| p.1);
        Flat {
            places: places.map(|p| whole(p)).collect(),
            grown: has("decoration"),
            lakes: has("lake") || has("lava_lake"),
            layers: self.layers,
            biome: self.biome,
        }
    }
    fn height(&self) -> i32 {
        self.layers.iter().map(|l| l.0).sum()
    }
    /// One of the menu's `maker_` requests, and the new code.
    pub fn change(&mut self, what: &str, at: usize, by: f64) -> String {
        let room = HIGHEST - self.height();
        match what {
            "maker_add" if at < BLOCKS.len() && room > 0 => {
                self.layers.push((1, whole(BLOCKS[at])));
            }
            "maker_layer" if at < self.layers.len() => {
                let count = (by as i32).min(room + self.layers[at].0);
                if count < 1 {
                    self.layers.remove(at);
                } else {
                    self.layers[at].0 = count;
                }
            }
            "maker_move" if at < self.layers.len() => {
                let to = at as i64 + by as i64;
                if (0..self.layers.len() as i64).contains(&to) {
                    self.layers.swap(at, to as usize);
                }
            }
            _ => {}
        }
        self.code()
    }
    /// For the menu, with the highest layer first.
    pub fn view(&self) -> Value {
        let one = |id: usize, block: &str, count: i32| {
            let short = block.rsplit(':').next().unwrap_or(block);
            let mut name = short.replace('_', " ");
            if let Some(first) = name.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            // Water and lava have no item of their own.
            let item = match short {
                "water" | "lava" => format!("minecraft:{short}_bucket"),
                _ => block.into(),
            };
            json!({"id": id, "name": name, "item": item, "count": count})
        };
        let layers = self.layers.iter().enumerate().rev();
        let blocks = BLOCKS.iter().enumerate();
        json!({
            "layers": layers.map(|(i, l)| one(i, &l.1, l.0)).collect::<Value>(),
            "blocks": blocks.map(|(i, b)| one(i, &whole(b), 1)).collect::<Value>(),
            "height": self.height(),
        })
    }
}

/// The rules for a new world, which the menu writes the way 1.8.9 calls them.
pub fn rules(words: &str) -> Vec<(&'static str, &'static str)> {
    let known = |word: &str| {
        Some(match word {
            "keepInventory=true" => ("keep_inventory", "true"),
            "doDaylightCycle=false" => ("advance_time", "false"),
            "doMobSpawning=false" => ("spawn_mobs", "false"),
            "mobGriefing=false" => ("mob_griefing", "false"),
            "doFireTick=false" => ("fire_spread_radius_around_player", "0"),
            "naturalRegeneration=false" => ("natural_health_regeneration", "false"),
            _ => return None,
        })
    };
    words.split_whitespace().filter_map(known).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layers_of_both_games_are_read_and_changed() {
        let old = "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass,minecraft:wool:3;12;village,biome_1(distance=9),lake";
        let mut maker = Maker::read(old);
        assert_eq!(maker.layers[2].1, "minecraft:grass_block");
        assert_eq!(maker.layers[3].1, "minecraft:white_wool");
        assert_eq!(maker.change("maker_move", 0, -1.), maker.code());
        maker.change("maker_layer", 1, 999.);
        assert_eq!(maker.height(), HIGHEST);
        maker.change("maker_add", 0, 0.);
        assert_eq!(maker.layers.len(), 4);
        maker.change("maker_layer", 1, 0.);
        maker.change("maker_move", 0, 1.);
        let code = maker.change("maker_add", 18, 0.);
        assert!(code.starts_with(
            "minecraft:grass_block,minecraft:bedrock,minecraft:white_wool,minecraft:water;minecraft:snowy_plains;"
        ));
        let again = Maker::read(&code);
        assert_eq!(again.code(), code);
        assert_eq!(again.view()["layers"][0]["item"], "minecraft:water_bucket");
        let flat = again.flat();
        assert_eq!(flat.places.len(), 5);
        assert!(flat.lakes && !flat.grown);
        for odd in ["", ";;;;", "x*y,*,3*;minecraft:", "9999999999999*minecraft:dirt"] {
            Maker::read(odd).view();
        }
        assert_eq!(rules("keepInventory=true odd").len(), 1);
    }
}
