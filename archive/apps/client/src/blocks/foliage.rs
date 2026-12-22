//! Species and decay metadata follow the [1.8 block table](https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/blocks.json).
//! [Legacy texture keys](https://github.com/HypixelDev/ResourcePackConverter/blob/master/src/main/resources/blocks.json#L188-L193).

/// Kestrel's fixed species tints apply to both local textures and the fallback.
/// The two high metadata bits describe decay and never change the material.
pub(super) fn foliage(state: u16) -> Option<(&'static str, [u8; 3])> {
    match (state >> 4, state & 3) {
        (18, 0) => Some(("blocks/leaves_oak", [111, 156, 83])),
        (18, 1) => Some(("blocks/leaves_spruce", [83, 128, 110])),
        (18, 2) => Some(("blocks/leaves_birch", [141, 168, 91])),
        (18, 3) => Some(("blocks/leaves_jungle", [79, 151, 81])),
        (161, 0) => Some(("blocks/leaves_acacia", [143, 151, 76])),
        (161, 1) => Some(("blocks/leaves_big_oak", [84, 122, 68])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::foliage;

    #[test]
    fn every_decay_combination_keeps_the_species_texture_and_tint() {
        for (id, species, path) in [
            (18, 0, "blocks/leaves_oak"),
            (18, 1, "blocks/leaves_spruce"),
            (18, 2, "blocks/leaves_birch"),
            (18, 3, "blocks/leaves_jungle"),
            (161, 0, "blocks/leaves_acacia"),
            (161, 1, "blocks/leaves_big_oak"),
        ] {
            let base = (id << 4) | species;
            let (texture, tint) = foliage(base).unwrap();
            assert_eq!(texture, path);
            assert_ne!(tint, [0; 3]);
            for flags in [4, 8, 12] {
                assert_eq!(foliage(base | flags), Some((texture, tint)));
            }
        }
    }

    #[test]
    fn no_other_state_aliases_a_leaf() {
        for state in 0..=u16::MAX {
            let valid = match state >> 4 {
                18 => true,
                161 => matches!(state & 15, 0 | 1 | 4 | 5 | 8 | 9 | 12 | 13),
                _ => false,
            };
            assert_eq!(foliage(state).is_some(), valid, "state {state}");
        }
    }
}
