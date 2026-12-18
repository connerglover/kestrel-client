//! Base terrain of the supplied 1.8.9 default superflat preset.
//!
//! In net/minecraft/world/gen/FlatWorldHelper.java, createDefault (242–250)
//! selects one bedrock, two dirt and one grass layer. updateLayerLevel (35–41)
//! accumulates thickness from zero. world/chunk/FlatChunkGenerator.java:84–94
//! fills those half-open ranges before structures. This lookup excludes village
//! placement, biome data, custom presets and changes made after generation.

/// Return the legacy block ID at height `y`, treating out-of-world queries as air.
pub fn block(y: i32) -> u8 {
    // net/minecraft/block/Block.java:897–913 registers the numeric block IDs.
    match y {
        0 => 7,     // bedrock
        1..=2 => 3, // dirt
        3 => 2,     // grass
        _ => 0,     // air
    }
}

#[cfg(test)]
mod tests {
    use super::block;

    #[test]
    fn default_column_has_four_solid_blocks() {
        assert_eq!([0, 1, 2, 3].map(block), [7, 3, 3, 2]);
        assert!((4..256).all(|y| block(y) == 0));
    }

    #[test]
    fn out_of_world_heights_do_not_wrap() {
        for y in [i32::MIN, -1, 256, i32::MAX] {
            assert_eq!(block(y), 0);
        }
    }
}
