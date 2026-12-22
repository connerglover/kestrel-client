//! Full glass and ice cubes. RGB values are original fallbacks for missing tiles.
//! IDs: <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/blocks.json>
//! Metadata: <https://www.digminecraft.com/lists/item_name_list_pc_1_8.php>
//! Names: <https://convertmcpack.net/pages/item_lists/oneEightNine.js>

// Ordered by the low nibble of the wire state. Light gray uses "silver" in 1.8.9.
const STAINED: [(&str, [u8; 3]); 16] = [
    ("blocks/glass_white", [244, 246, 244]),
    ("blocks/glass_orange", [240, 146, 65]),
    ("blocks/glass_magenta", [205, 93, 193]),
    ("blocks/glass_light_blue", [105, 188, 234]),
    ("blocks/glass_yellow", [248, 213, 76]),
    ("blocks/glass_lime", [148, 206, 72]),
    ("blocks/glass_pink", [246, 154, 181]),
    ("blocks/glass_gray", [86, 94, 106]),
    ("blocks/glass_silver", [174, 181, 185]),
    ("blocks/glass_cyan", [44, 161, 170]),
    ("blocks/glass_purple", [141, 85, 192]),
    ("blocks/glass_blue", [65, 105, 191]),
    ("blocks/glass_brown", [138, 97, 66]),
    ("blocks/glass_green", [84, 136, 66]),
    ("blocks/glass_red", [202, 67, 68]),
    ("blocks/glass_black", [34, 37, 47]),
];

pub(super) fn glass(state: u16) -> Option<(&'static str, [u8; 3])> {
    match (state >> 4, state & 0xf) {
        (20, 0) => Some(("blocks/glass", [203, 231, 237])),
        (79, 0) => Some(("blocks/ice", [135, 186, 235])),
        (95, variant) => Some(STAINED[usize::from(variant)]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::glass;

    #[test]
    fn stained_glass_uses_legacy_color_order_and_filenames() {
        let colors = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "silver",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ];
        for (meta, color) in colors.into_iter().enumerate() {
            let (key, _) = glass((95 << 4) | meta as u16).unwrap();
            assert_eq!(key, format!("blocks/glass_{color}"));
        }
    }

    #[test]
    fn only_the_eighteen_exact_states_resolve() {
        assert_eq!(glass(20 << 4).unwrap().0, "blocks/glass");
        assert_eq!(glass(79 << 4).unwrap().0, "blocks/ice");
        // Includes all pane states, packed ice, high-ID aliases and invalid metadata.
        assert_eq!((0..=u16::MAX).filter_map(glass).count(), 18);
    }
}
