//! What the renderer's shaders and materials know a block of today as. They were made for
//! Minecraft 1.8.9 and go by its names and numbers.
use kestrel_seam::Kind;

const WOODS: [&str; 12] = [
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
    "poplar", "crimson", "warped",
];
const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
/// Pictures with another name or a material that fits.
#[rustfmt::skip]
const PICTURES: [(&str, &str); 84] = [
    ("grass_block_side", "grass_side"), ("grass_block_top", "grass_top"),
    ("grass_block_side_overlay", "grass_side_overlay"), ("grass_block_snow", "grass_side_snowed"),
    ("dirt_path_top", "dirt"), ("dirt_path_side", "dirt"), ("rooted_dirt", "dirt"), ("mud", "farmland_wet"),
    ("packed_mud", "hardened_clay"), ("mud_bricks", "brick"), ("podzol_top", "dirt_podzol_top"),
    ("podzol_side", "dirt_podzol_side"), ("farmland", "farmland_dry"), ("farmland_moist", "farmland_wet"),
    ("moss_block", "grass_top"), ("pale_moss_block", "grass_top"), ("moss_carpet", "grass_top"),
    ("granite", "stone_granite"), ("diorite", "stone_diorite"), ("andesite", "stone_andesite"),
    ("polished_granite", "stone_granite_smooth"), ("polished_diorite", "stone_diorite_smooth"),
    ("polished_andesite", "stone_andesite_smooth"), ("smooth_stone", "stone_slab_top"),
    ("smooth_stone_slab_side", "stone_slab_side"), ("mossy_cobblestone", "cobblestone_mossy"),
    ("stone_bricks", "stonebrick"), ("mossy_stone_bricks", "stonebrick_mossy"),
    ("cracked_stone_bricks", "stonebrick_cracked"), ("chiseled_stone_bricks", "stonebrick_carved"),
    ("bricks", "brick"), ("sandstone", "sandstone_normal"), ("cut_sandstone", "sandstone_smooth"),
    ("chiseled_sandstone", "sandstone_carved"), ("red_sandstone", "red_sandstone_normal"),
    ("cut_red_sandstone", "red_sandstone_smooth"), ("chiseled_red_sandstone", "red_sandstone_carved"),
    ("terracotta", "hardened_clay"), ("nether_bricks", "nether_brick"), ("red_nether_bricks", "nether_brick"),
    ("nether_quartz_ore", "quartz_ore"), ("nether_gold_ore", "gold_ore"), ("nether_portal", "portal"),
    ("end_stone_bricks", "end_stone"), ("prismarine", "prismarine_rough"),
    ("dark_prismarine", "prismarine_dark"), ("packed_ice", "ice_packed"), ("blue_ice", "ice_packed"),
    ("wet_sponge", "sponge_wet"), ("slime_block", "slime"), ("spawner", "mob_spawner"),
    ("cobweb", "web"), ("sugar_cane", "reeds"), ("lily_pad", "waterlily"), ("dead_bush", "deadbush"),
    ("short_grass", "tallgrass"), ("bush", "tallgrass"), ("firefly_bush", "tallgrass"),
    ("tall_grass_top", "tallgrass"), ("tall_grass_bottom", "tallgrass"), ("large_fern_top", "fern"),
    ("large_fern_bottom", "fern"), ("fire_0", "fire_layer_0"), ("fire_1", "fire_layer_1"),
    ("soul_fire_0", "fire_layer_0"), ("soul_fire_1", "fire_layer_1"), ("torch", "torch_on"),
    ("redstone_torch", "redstone_torch_on"), ("redstone_torch_off", "redstone_torch_off"),
    ("redstone_lamp", "redstone_lamp_off"), ("powered_rail", "rail_golden"),
    ("powered_rail_on", "rail_golden_powered"), ("rail", "rail_normal"), ("rail_corner", "rail_normal_turned"),
    ("jack_o_lantern", "pumpkin_face_on"), ("carved_pumpkin", "pumpkin_face_off"),
    ("iron_door_top", "door_iron_upper"), ("iron_door_bottom", "door_iron_lower"),
    ("end_portal_frame_eye", "endframe_eye"), ("netherite_block", "iron_block"),
    ("lantern", "glowstone"), ("soul_torch", "glowstone"), ("shroomlight", "glowstone"),
    ("end_rod", "sea_lantern"),
];
const FLOWERS: [&str; 22] = [
    "dandelion",
    "golden_dandelion",
    "poppy",
    "blue_orchid",
    "allium",
    "azure_bluet",
    "red_tulip",
    "orange_tulip",
    "white_tulip",
    "pink_tulip",
    "oxeye_daisy",
    "cornflower",
    "lily_of_the_valley",
    "wither_rose",
    "torchflower",
    "open_eyeblossom",
    "closed_eyeblossom",
    "sunflower_top",
    "lilac_top",
    "lilac_bottom",
    "peony_top",
    "peony_bottom",
];
/// By how their names end: what glows, by itself or with a fire in it.
const GLOWING: [&str; 7] = [
    "_froglight_side",
    "_froglight_top",
    "_lit",
    "_lit_powered",
    "campfire_fire",
    "_emissive",
    "copper_torch",
];

/// The old name of a block's picture, or its own.
fn picture(name: &str) -> String {
    if let Some((_, old)) = PICTURES.iter().find(|p| p.0 == name) {
        return (*old).into();
    }
    if FLOWERS.contains(&name) {
        return format!("flower_{name}");
    }
    if GLOWING.iter().any(|end| name.ends_with(end)) {
        return "glowstone".into();
    }
    if let Some(of) = name
        .strip_prefix("deepslate_")
        .filter(|n| n.ends_with("_ore"))
    {
        return of.into();
    }
    let any = |n: &str| WOODS.contains(&n);
    let wood = |n: &str| if n == "dark_oak" { "big_oak" } else { n }.to_string();
    let bare = name.strip_prefix("stripped_").unwrap_or(name);
    for (end, old) in [
        ("_leaves", "leaves_"),
        ("_planks", "planks_"),
        ("_sapling", "sapling_"),
        ("_log", "log_"),
        ("_stem", "log_"),
        ("_log_top", "log_"),
        ("_stem_top", "log_"),
        ("_door_top", "door_"),
        ("_door_bottom", "door_"),
    ] {
        if let Some(of) = bare.strip_suffix(end)
            && (any(of) || end == "_leaves")
        {
            return old.to_string() + &wood(of);
        }
    }
    if name.ends_with("_trapdoor") && any(name.trim_end_matches("_trapdoor")) {
        return "trapdoor".into();
    }
    for (end, old) in [
        ("_stained_glass", "glass_"),
        ("_stained_glass_pane_top", "glass_pane_top_"),
        ("_wool", "wool_colored_"),
        ("_terracotta", "hardened_clay_stained_"),
        ("_concrete", "stone_"),
        ("_concrete_powder", "sand#"),
    ] {
        if let Some(of) = name.strip_suffix(end)
            && COLORS.contains(&of)
        {
            return old.to_string() + if of == "light_gray" { "silver" } else { of };
        }
    }
    if name.contains("copper") && !name.ends_with("_ore") {
        return "iron_block".into();
    }
    if name.contains("deepslate") || name.contains("tuff") || name.contains("blackstone") {
        return "stone".into();
    }
    name.replace("_stage", "_stage_")
        .replace("destroy_stage__", "destroy_stage_")
}

/// The sheet's name for every picture. All are different, and after a # comes what only
/// tells them apart.
pub fn pictures(names: &[String]) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    let all = names.iter().enumerate().map(|(i, name)| {
        let name = name.rsplit_once(':').map_or(&name[..], |n| n.1);
        let Some(own) = name.strip_prefix("block/") else {
            return format!("minecraft:{name}#{i}");
        };
        let old = format!("minecraft:blocks/{}", picture(own));
        // The first with a name keeps it, since some are looked up by it. That has to be the
        // one that really had it.
        let first = !own.starts_with("soul_") && !own.starts_with("deepslate_");
        if first && used.insert(old.clone()) {
            old
        } else {
            format!("{old}#{own}")
        }
    });
    all.collect()
}

/// The picture that says what the held item is made of.
pub fn held(item: &str, names: &[String]) -> String {
    let block = format!("minecraft:blocks/{}", picture(item));
    if names.contains(&block) {
        return block;
    }
    let old = item.replace("golden_", "gold_").replace("wooden_", "wood_");
    format!("minecraft:items/{old}")
}

/// Blocks that shaders look for by number, or that stand for others like them.
#[rustfmt::skip]
const NUMBERS: [(&str, u8); 52] = [
    ("grass_block", 2), ("bedrock", 7), ("water", 9), ("bubble_column", 9), ("lava", 11), ("gold_ore", 14),
    ("iron_ore", 15), ("coal_ore", 16), ("glass", 20), ("lapis_ore", 21), ("short_grass", 31), ("fern", 31),
    ("dead_bush", 32), ("dandelion", 37), ("poppy", 38), ("bookshelf", 47), ("obsidian", 49), ("torch", 50),
    ("wall_torch", 50), ("fire", 51), ("soul_fire", 51), ("diamond_ore", 56), ("wheat", 59),
    ("ladder", 65), ("redstone_ore", 73), ("redstone_torch", 76), ("redstone_wall_torch", 76), ("snow", 78),
    ("ice", 79), ("frosted_ice", 79), ("snow_block", 80), ("cactus", 81), ("sugar_cane", 83),
    ("glowstone", 89), ("shroomlight", 89), ("nether_portal", 90), ("jack_o_lantern", 91), ("iron_bars", 101),
    ("glass_pane", 102), ("vine", 106), ("lily_pad", 111), ("emerald_ore", 129), ("beacon", 138),
    ("nether_quartz_ore", 153), ("slime_block", 165), ("sea_lantern", 169), ("tall_grass", 175),
    ("large_fern", 175), ("sunflower", 175), ("lilac", 175), ("rose_bush", 175), ("peony", 175),
];
/// By how a name ends, for blocks with holes.
#[rustfmt::skip]
const LIKE: [(&str, u8); 14] = [
    ("_stained_glass", 95), ("_stained_glass_pane", 160), ("_slab", 44), ("_stairs", 53), ("_fence", 85),
    ("_wall", 139), ("_door", 64), ("_trapdoor", 96), ("_carpet", 171), ("_sapling", 6), ("_tulip", 38),
    ("_fence_gate", 107), ("_bed", 26), ("lantern", 50),
];
/// From here on no old block has a number. Solid ones get one by their color.
const FREE: u8 = 198;

fn by_color(c: [u8; 3]) -> u8 {
    FREE + c[0] / 64 * 12 + c[1] / 64 * 3 + c[2] / 86
}
fn number(kind: &Kind) -> u8 {
    let name = kind.name.strip_prefix("minecraft:").unwrap_or(&kind.name);
    let ore = name.strip_prefix("deepslate_").unwrap_or(name);
    if name.ends_with("_leaves") {
        return 18;
    }
    let fits = |id: u8| kind.solid || !matches!(id, 2 | 7 | 47 | 49 | 80);
    if let Some((_, id)) = NUMBERS.iter().find(|n| n.0 == ore)
        && fits(*id)
        // Some only glow in one of their states.
        && (kind.light > 0 || !matches!(id, 76 | 89 | 91 | 138 | 169))
    {
        return *id;
    }
    match (kind.solid, kind.light) {
        (true, 9..) => 89,
        (true, _) => by_color(kind.color),
        (false, 9..) if !name.ends_with("glass") => 50,
        _ => LIKE.iter().find(|l| name.ends_with(l.0)).map_or(0, |l| l.1),
    }
}

/// The number of every kind of block, and the color of every number with whether it is solid,
/// as one integer each.
pub fn numbers(kinds: &[Kind]) -> (Vec<u8>, [i32; 256]) {
    let all: Vec<u8> = kinds.iter().map(number).collect();
    let mut sums = [[0_u32; 4]; 256];
    for (kind, id) in kinds.iter().zip(&all).filter(|k| k.0.color != [0; 3]) {
        let sum = &mut sums[usize::from(*id)];
        for (s, c) in sum.iter_mut().zip(kind.color) {
            *s += u32::from(c);
        }
        sum[3] += 1;
    }
    let solid = |id: usize| {
        let mut of = kinds
            .iter()
            .zip(&all)
            .filter(|k| usize::from(*k.1) == id)
            .peekable();
        id == 18 || of.peek().is_some() && of.all(|k| k.0.solid)
    };
    let colors = std::array::from_fn(|id| {
        let [r, g, b, count] = sums[id];
        let [r, g, b] = match count {
            0 => [0x66; 3],
            n => [r, g, b].map(|c| (c / n) as u8),
        };
        i32::from_be_bytes([u8::from(solid(id)), r, g, b])
    });
    (all, colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_have_the_names_that_materials_go_by() {
        let new = [
            "minecraft:block/dark_oak_leaves",
            "minecraft:block/soul_fire_0",
            "minecraft:block/fire_0",
            "minecraft:block/deepslate_gold_ore",
            "minecraft:block/gold_ore",
            "minecraft:block/torch",
            "minecraft:block/destroy_stage_4",
            "minecraft:block/wheat_stage7",
            "minecraft:block/light_gray_wool",
            "minecraft:block/water_still",
            "minecraft:block/red_stained_glass",
            "minecraft:block/stripped_oak_log",
            "minecraft:entity/chest/normal",
            "",
        ];
        let old = pictures(&new.map(Into::into));
        let want = [
            "minecraft:blocks/leaves_big_oak",
            "minecraft:blocks/fire_layer_0#soul_fire_0",
            "minecraft:blocks/fire_layer_0",
            "minecraft:blocks/gold_ore#deepslate_gold_ore",
            "minecraft:blocks/gold_ore",
            "minecraft:blocks/torch_on",
            "minecraft:blocks/destroy_stage_4",
            "minecraft:blocks/wheat_stage_7",
            "minecraft:blocks/wool_colored_silver",
            "minecraft:blocks/water_still",
            "minecraft:blocks/glass_red",
            "minecraft:blocks/log_oak",
            "minecraft:entity/chest/normal#12",
            "minecraft:#13",
        ];
        assert_eq!(old, want);
    }

    #[test]
    fn a_number_never_stands_for_solid_and_open_blocks() {
        let kind = |name: &str, solid, light, color| Kind {
            name: format!("minecraft:{name}"),
            solid,
            light,
            color,
        };
        let kinds = [
            kind("air", false, 0, [0; 3]),
            kind("oak_slab", false, 0, [140, 110, 70]),
            kind("oak_slab", true, 0, [140, 110, 70]),
            kind("magma_block", true, 3, [110, 0, 0]),
            kind("lantern", false, 15, [160; 3]),
            kind("ochre_froglight", true, 15, [240, 230, 150]),
            kind("cherry_leaves", false, 0, [240, 130, 160]),
            kind("redstone_torch", false, 0, [0; 3]),
        ];
        let (all, colors) = numbers(&kinds);
        assert_eq!(all[..2], [0, 44]);
        assert_eq!(all[4..], [50, 89, 18, 0]);
        assert!(all[2] >= FREE && all[3] >= FREE);
        let solid = |i: usize| colors[usize::from(all[i])] >> 24 != 0;
        assert_eq!(
            [0, 1, 2, 4, 5, 6].map(solid),
            [false, false, true, false, true, true]
        );
        assert_eq!(by_color([255; 3]), 245);
    }
}
