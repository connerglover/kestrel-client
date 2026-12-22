//! Full cubes, with separate tables for opaque and host-approved alpha states.
//!
//! IDs and metadata: https://www.digminecraft.com/lists/item_name_list_pc_1_8.php
//! Texture filenames: https://convertmcpack.net/pages/item_lists.html (Java 1.8.9).
//! Colors are original placeholders. Biome tint and state-dependent overlays are separate.

mod foliage;
mod glass;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Leaves,
    Clear,
    Stained,
    Ice,
}

impl Surface {
    // Small original masks. Pack textures supply their own alpha instead.
    pub(crate) fn mask(self) -> [u8; 64] {
        std::array::from_fn(|i| {
            let (x, y) = (i % 8, i / 8);
            match self {
                Self::Leaves => {
                    const ROWS: [u8; 8] = [0x6e, 0xf7, 0x39, 0xdc, 0xfa, 0x8f, 0x73, 0xb6];
                    if ROWS[y] & (1 << x) == 0 { 0 } else { 255 }
                }
                Self::Clear | Self::Stained if x == 0 || y == 0 => 158,
                Self::Clear => 36,
                Self::Stained => 110,
                Self::Ice => {
                    if (x + 2 * y) % 11 == 3 {
                        185
                    } else {
                        125
                    }
                }
            }
        })
    }
}

pub(crate) fn alpha_states() -> impl Iterator<Item = (u16, &'static str, [u8; 3], Surface)> {
    [18u16, 20, 79, 95, 161].into_iter().flat_map(|id| {
        (0..16).filter_map(move |meta| {
            let state = (id << 4) | meta;
            let (key, color) = foliage::foliage(state).or_else(|| glass::glass(state))?;
            let kind = match id {
                18 | 161 => Surface::Leaves,
                20 => Surface::Clear,
                79 => Surface::Ice,
                _ => Surface::Stained,
            };
            Some((state, key, color, kind))
        })
    })
}

/// Only exact wire states with an opaque, full-cube material.
pub(crate) fn opaque_cube(state: u16) -> bool {
    BLOCKS
        .binary_search_by_key(&state, |block| (block.id << 4) | u16::from(block.meta))
        .is_ok()
}

pub(crate) fn mapped(state: u16) -> bool {
    opaque_cube(state) || alpha_states().any(|(word, ..)| word == state)
}

pub(crate) struct Block {
    pub id: u16,
    pub meta: u8,
    pub side: &'static str,
    pub top: &'static str,
    pub bottom: &'static str,
    pub color: [u8; 3],
}

macro_rules! cube {
    ($id:literal, $meta:literal, $color:expr, $all:literal) => {
        cube!($id, $meta, $color, $all, $all, $all)
    };
    ($id:literal, $meta:literal, $color:expr, $side:literal, $ends:literal) => {
        cube!($id, $meta, $color, $side, $ends, $ends)
    };
    ($id:literal, $meta:literal, $color:expr, $side:literal, $top:literal, $bottom:literal) => {
        Block {
            id: $id,
            meta: $meta,
            side: concat!("blocks/", $side),
            top: concat!("blocks/", $top),
            bottom: concat!("blocks/", $bottom),
            color: $color,
        }
    };
}

pub(crate) const BLOCKS: &[Block] = &[
    cube!(1, 0, [126, 126, 123], "stone"),
    cube!(1, 1, [149, 104, 86], "stone_granite"),
    cube!(1, 2, [155, 109, 91], "stone_granite_smooth"),
    cube!(1, 3, [184, 183, 178], "stone_diorite"),
    cube!(1, 4, [192, 191, 187], "stone_diorite_smooth"),
    cube!(1, 5, [129, 130, 126], "stone_andesite"),
    cube!(1, 6, [139, 140, 136], "stone_andesite_smooth"),
    cube!(2, 0, [114, 82, 54], "grass_side", "grass_top", "dirt"),
    cube!(3, 0, [114, 82, 54], "dirt"),
    cube!(3, 1, [105, 79, 58], "coarse_dirt"),
    cube!(
        3,
        2,
        [101, 73, 48],
        "dirt_podzol_side",
        "dirt_podzol_top",
        "dirt"
    ),
    cube!(4, 0, [112, 112, 109], "cobblestone"),
    cube!(5, 0, [164, 130, 82], "planks_oak"),
    cube!(5, 1, [112, 84, 52], "planks_spruce"),
    cube!(5, 2, [196, 176, 123], "planks_birch"),
    cube!(5, 3, [153, 109, 80], "planks_jungle"),
    cube!(5, 4, [168, 89, 54], "planks_acacia"),
    cube!(5, 5, [66, 46, 31], "planks_big_oak"),
    cube!(7, 0, [66, 65, 64], "bedrock"),
    cube!(12, 0, [216, 201, 152], "sand"),
    cube!(12, 1, [183, 103, 52], "red_sand"),
    cube!(13, 0, [128, 120, 119], "gravel"),
    cube!(14, 0, [137, 126, 98], "gold_ore"),
    cube!(15, 0, [143, 130, 115], "iron_ore"),
    cube!(16, 0, [102, 102, 98], "coal_ore"),
    cube!(17, 0, [102, 78, 47], "log_oak", "log_oak_top"),
    cube!(17, 1, [68, 52, 31], "log_spruce", "log_spruce_top"),
    cube!(17, 2, [183, 182, 162], "log_birch", "log_birch_top"),
    cube!(17, 3, [114, 85, 52], "log_jungle", "log_jungle_top"),
    cube!(19, 0, [182, 174, 62], "sponge"),
    cube!(19, 1, [153, 156, 59], "sponge_wet"),
    cube!(21, 0, [101, 113, 137], "lapis_ore"),
    cube!(22, 0, [41, 66, 147], "lapis_block"),
    cube!(
        24,
        0,
        [213, 198, 153],
        "sandstone_normal",
        "sandstone_top",
        "sandstone_bottom"
    ),
    cube!(
        24,
        1,
        [211, 196, 151],
        "sandstone_carved",
        "sandstone_top",
        "sandstone_bottom"
    ),
    cube!(
        24,
        2,
        [215, 199, 154],
        "sandstone_smooth",
        "sandstone_top",
        "sandstone_top"
    ),
    cube!(25, 0, [115, 75, 46], "noteblock"),
    cube!(35, 0, [227, 225, 219], "wool_colored_white"),
    cube!(35, 1, [224, 123, 34], "wool_colored_orange"),
    cube!(35, 2, [180, 72, 160], "wool_colored_magenta"),
    cube!(35, 3, [97, 169, 218], "wool_colored_light_blue"),
    cube!(35, 4, [232, 192, 40], "wool_colored_yellow"),
    cube!(35, 5, [118, 179, 40], "wool_colored_lime"),
    cube!(35, 6, [224, 128, 157], "wool_colored_pink"),
    cube!(35, 7, [67, 70, 71], "wool_colored_gray"),
    cube!(35, 8, [149, 148, 143], "wool_colored_silver"),
    cube!(35, 9, [43, 130, 143], "wool_colored_cyan"),
    cube!(35, 10, [119, 56, 167], "wool_colored_purple"),
    cube!(35, 11, [51, 69, 154], "wool_colored_blue"),
    cube!(35, 12, [110, 73, 46], "wool_colored_brown"),
    cube!(35, 13, [77, 105, 41], "wool_colored_green"),
    cube!(35, 14, [155, 45, 41], "wool_colored_red"),
    cube!(35, 15, [30, 28, 34], "wool_colored_black"),
    cube!(41, 0, [234, 191, 48], "gold_block"),
    cube!(42, 0, [208, 208, 203], "iron_block"),
    cube!(45, 0, [155, 94, 77], "brick"),
    cube!(46, 0, [184, 65, 47], "tnt_side", "tnt_top", "tnt_bottom"),
    cube!(47, 0, [121, 89, 60], "bookshelf", "planks_oak"),
    cube!(48, 0, [105, 117, 82], "cobblestone_mossy"),
    cube!(49, 0, [41, 33, 61], "obsidian"),
    cube!(56, 0, [109, 140, 131], "diamond_ore"),
    cube!(57, 0, [71, 203, 185], "diamond_block"),
    cube!(73, 0, [134, 101, 98], "redstone_ore"),
    cube!(74, 0, [134, 101, 98], "redstone_ore"),
    cube!(80, 0, [229, 238, 241], "snow"),
    cube!(82, 0, [154, 161, 173], "clay"),
    cube!(87, 0, [112, 54, 54], "netherrack"),
    cube!(89, 0, [191, 152, 88], "glowstone"),
    cube!(98, 0, [122, 122, 117], "stonebrick"),
    cube!(98, 1, [110, 120, 93], "stonebrick_mossy"),
    cube!(98, 2, [114, 114, 110], "stonebrick_cracked"),
    cube!(98, 3, [128, 128, 123], "stonebrick_carved"),
    cube!(103, 0, [128, 141, 49], "melon_side", "melon_top"),
    cube!(
        110,
        0,
        [113, 92, 82],
        "mycelium_side",
        "mycelium_top",
        "dirt"
    ),
    cube!(112, 0, [55, 31, 37], "nether_brick"),
    cube!(121, 0, [221, 224, 161], "end_stone"),
    cube!(123, 0, [110, 77, 56], "redstone_lamp_off"),
    cube!(124, 0, [198, 139, 79], "redstone_lamp_on"),
    cube!(129, 0, [110, 135, 116], "emerald_ore"),
    cube!(133, 0, [45, 185, 92], "emerald_block"),
    cube!(152, 0, [174, 28, 22], "redstone_block"),
    cube!(153, 0, [138, 85, 80], "quartz_ore"),
    cube!(
        155,
        0,
        [228, 220, 206],
        "quartz_block_side",
        "quartz_block_top",
        "quartz_block_bottom"
    ),
    cube!(
        155,
        1,
        [224, 217, 205],
        "quartz_block_chiseled",
        "quartz_block_chiseled_top"
    ),
    cube!(
        155,
        2,
        [226, 217, 202],
        "quartz_block_lines",
        "quartz_block_lines_top"
    ),
    cube!(162, 0, [107, 100, 91], "log_acacia", "log_acacia_top"),
    cube!(162, 1, [61, 45, 30], "log_big_oak", "log_big_oak_top"),
    cube!(168, 0, [91, 150, 142], "prismarine_rough"),
    cube!(168, 1, [93, 163, 151], "prismarine_bricks"),
    cube!(168, 2, [52, 92, 81], "prismarine_dark"),
    cube!(169, 0, [175, 216, 201], "sea_lantern"),
    cube!(170, 0, [165, 137, 34], "hay_block_side", "hay_block_top"),
    cube!(172, 0, [155, 94, 71], "hardened_clay"),
    cube!(173, 0, [32, 31, 31], "coal_block"),
    cube!(174, 0, [143, 169, 231], "ice_packed"),
    cube!(
        179,
        0,
        [177, 98, 54],
        "red_sandstone_normal",
        "red_sandstone_top",
        "red_sandstone_bottom"
    ),
    cube!(
        179,
        1,
        [174, 97, 55],
        "red_sandstone_carved",
        "red_sandstone_top",
        "red_sandstone_bottom"
    ),
    cube!(
        179,
        2,
        [177, 100, 56],
        "red_sandstone_smooth",
        "red_sandstone_top",
        "red_sandstone_top"
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn state(id: u16, meta: u8) -> Option<&'static Block> {
        BLOCKS
            .iter()
            .find(|block| block.id == id && block.meta == meta)
    }

    #[test]
    fn catalog_is_sorted_unique_and_bounded() {
        assert!(BLOCKS.len() <= 150);
        assert!(
            BLOCKS
                .windows(2)
                .all(|pair| { (pair[0].id, pair[0].meta) < (pair[1].id, pair[1].meta) })
        );
        let mut textures = BTreeSet::new();
        for block in BLOCKS {
            assert!((1..=0xfff).contains(&block.id));
            assert!(block.meta <= 0xf);
            assert_ne!(block.color, [0; 3]);
            for path in [block.side, block.top, block.bottom] {
                let filename = path.strip_prefix("blocks/").unwrap();
                assert!(!filename.is_empty());
                assert!(
                    filename
                        .bytes()
                        .all(|b| { b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' })
                );
                textures.insert(path);
            }
        }
        assert!(textures.len() <= 200);
    }

    #[test]
    fn only_catalogued_opaque_variants_are_opaque_cubes() {
        for block in BLOCKS {
            let word = (block.id << 4) | u16::from(block.meta);
            assert!(opaque_cube(word) && mapped(word), "opaque {word}");
        }
        for (word, ..) in alpha_states() {
            assert!(!opaque_cube(word) && mapped(word), "alpha {word}");
        }
        // Air, unsupported stone and glass variants, slab, unknown ID.
        for word in [0, (1 << 4) | 7, (20 << 4) | 1, 44 << 4, u16::MAX] {
            assert!(!opaque_cube(word) && !mapped(word), "unmapped {word}");
        }
    }

    #[test]
    fn canonical_variants_and_faces() {
        let grass = state(2, 0).unwrap();
        assert_eq!(grass.side, "blocks/grass_side");
        assert_eq!(grass.top, "blocks/grass_top");
        assert_eq!(grass.bottom, state(3, 0).unwrap().top);
        let log = state(162, 1).unwrap();
        assert_eq!(log.side, "blocks/log_big_oak");
        assert_eq!(log.top, "blocks/log_big_oak_top");
        assert_eq!(log.top, log.bottom);
        assert_eq!(state(1, 6).unwrap().top, "blocks/stone_andesite_smooth");
        assert_eq!(state(5, 5).unwrap().side, "blocks/planks_big_oak");
        assert_eq!(state(35, 8).unwrap().side, "blocks/wool_colored_silver");
        assert_eq!(state(35, 15).unwrap().side, "blocks/wool_colored_black");
        let wool: BTreeSet<_> = (0..16).map(|meta| state(35, meta).unwrap().side).collect();
        assert_eq!(wool.len(), 16);
    }

    #[test]
    fn unsupported_states_are_absent() {
        for (id, meta) in [
            (0, 0),
            (1, 7),
            (5, 6),
            (8, 0),
            (17, 4),
            (18, 0),
            (20, 0),
            (35, 16),
            (44, 0),
            (53, 0),
            (162, 2),
            (165, 0),
            (4095, 0),
        ] {
            assert!(state(id, meta).is_none(), "{id}:{meta}");
        }
    }
}
