// SPDX-License-Identifier: GPL-3.0-only
//! Headless full-cube diagnostic. Reads seven local textures without embedding
//! them. No model rotations, biome transitions, snow, light maps, AO or mipmaps.
//!
//! References in the supplied 1.8.9 tree under net/minecraft:
//! - client/render/model/CubeFace.java:6–41 and json/ModelElementTexture.java:21–44
//!   give unrotated corner order and UV orientation.
//! - client/render/model/BakedQuadFactory.java:80–97 gives byte face brightness.
//! - block/GrassBlock.java:43–44, world/biome/{PlainsBiome.java:15,Biome.java:413–429}
//!   and client/color/world/{BiomeColors.java:28–44,GrassColors.java:10–15}
//!   identify the uniform lowland plains tint. At temperature 0.8f and rainfall
//!   0.4f, the supplied textures/colormap/grass.png pixel (50,173) is #91BD59.
//! - files/assets/minecraft/models/block/{grass,grass_normal}.json separate
//!   the tinted cutout and top from the untinted side and bottom.

use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::Path;

type Tile = [[u8; 4]; 256];
const MAX_BYTES: u64 = 64 * 1024;
const PLAINS: [u8; 3] = [145, 189, 89];
const INVALID: [u8; 3] = [255, 0, 255];

pub struct Faces {
    stone: Tile,
    dirt: Tile,
    bedrock: Tile,
    oak: Tile,
    top: Tile,
    side: Tile,
    overlay: Tile,
}

fn linked(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn read_tile(root: &Path, name: &str) -> Result<Tile, String> {
    let path = root.join(name);
    let invalid = || format!("Missing or invalid diagnostic texture {name}");
    let ordinary = |m: &Metadata| m.is_file() && !linked(m) && (1..=MAX_BYTES).contains(&m.len());
    if !ordinary(&fs::symlink_metadata(&path).map_err(|_| invalid())?) {
        return Err(invalid());
    }
    let file = File::open(path).map_err(|_| invalid())?;
    let meta = file.metadata().map_err(|_| invalid())?;
    if !ordinary(&meta) {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    if bytes.len() as u64 != meta.len() {
        return Err(invalid());
    }
    crate::texture::decode(&bytes).map_err(|_| invalid())
}

impl Faces {
    /// Use an explicitly selected, stable local textures/blocks directory.
    /// Parent directories must be trusted against concurrent path replacement.
    pub fn load(root: &Path) -> Result<Self, String> {
        if !fs::symlink_metadata(root).is_ok_and(|m| m.is_dir() && !linked(&m)) {
            return Err("Expected a local diagnostic texture directory".into());
        }
        Ok(Self {
            stone: read_tile(root, "stone.png")?,
            dirt: read_tile(root, "dirt.png")?,
            bedrock: read_tile(root, "bedrock.png")?,
            oak: read_tile(root, "planks_oak.png")?,
            top: read_tile(root, "grass_top.png")?,
            side: read_tile(root, "grass_side.png")?,
            overlay: read_tile(root, "grass_side_overlay.png")?,
        })
    }

    /// Nearest texel at a block-local hit. Clamp edge roundoff to this face.
    /// Invalid normals, unsupported IDs and nonfinite hits appear magenta.
    pub fn sample(&self, id: u8, normal: [i32; 3], local: [f64; 3]) -> [u8; 3] {
        if !local.into_iter().all(f64::is_finite) {
            return INVALID;
        }
        let [x, y, z] = local;
        let (u, v, shade): (_, _, u32) = match normal {
            [0, 1, 0] => (x, z, 255),
            [0, -1, 0] => (x, 1.0 - z, 127),
            [0, 0, 1] => (x, 1.0 - y, 204),
            [0, 0, -1] => (1.0 - x, 1.0 - y, 204),
            [1, 0, 0] => (1.0 - z, 1.0 - y, 153),
            [-1, 0, 0] => (z, 1.0 - y, 153),
            _ => return INVALID,
        };
        let texel = |t: f64| ((t * 16.0) as usize).min(15);
        let i = texel(v) * 16 + texel(u);
        let (pixel, tinted) = match id {
            1 => (self.stone[i], false),
            2 if normal[1] == 1 => (self.top[i], true),
            2 if normal[1] == -1 => (self.dirt[i], false),
            // The supplied overlay has binary alpha, so only one layer contributes.
            2 if self.overlay[i][3] >= 128 => (self.overlay[i], true),
            2 => (self.side[i], false),
            3 => (self.dirt[i], false),
            5 => (self.oak[i], false),
            7 => (self.bedrock[i], false),
            _ => return INVALID,
        };
        std::array::from_fn(|c| {
            let tint = if tinted { u32::from(PLAINS[c]) } else { 255 };
            (u32::from(pixel[c]) * (shade * tint / 255) / 255) as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Faces {
        Faces {
            stone: std::array::from_fn(|i| [(i % 16) as u8 * 16, (i / 16) as u8 * 16, 255, 255]),
            dirt: [[255, 0, 0, 255]; 256],
            bedrock: [[0, 255, 0, 255]; 256],
            oak: [[0, 0, 255, 255]; 256],
            top: [[255; 4]; 256],
            side: [[255, 255, 0, 255]; 256],
            overlay: [[255, 255, 255, 0]; 256],
        }
    }

    #[test]
    fn asymmetric_hit_distinguishes_all_six_orientations() {
        let faces = fixture();
        let hit = [2.5 / 16.0, 5.5 / 16.0, 9.5 / 16.0];
        for (normal, expected) in [
            ([0, 1, 0], [32, 144, 255]),
            ([0, -1, 0], [15, 47, 127]),
            ([0, 0, 1], [25, 128, 204]),
            ([0, 0, -1], [166, 128, 204]),
            ([1, 0, 0], [57, 96, 153]),
            ([-1, 0, 0], [86, 96, 153]),
        ] {
            assert_eq!(faces.sample(1, normal, hit), expected);
        }
    }

    #[test]
    fn grass_tints_only_top_and_covered_side_pixels() {
        let mut faces = fixture();
        let p = [0.0, 1.0, 0.0];
        let south = [0, 0, 1];
        assert_eq!(faces.sample(2, [0, 1, 0], p), PLAINS);
        assert_eq!(faces.sample(2, [0, -1, 0], p), [127, 0, 0]);
        assert_eq!(faces.sample(2, south, p), [204, 204, 0]);
        faces.overlay[0][3] = 255;
        assert_eq!(faces.sample(2, south, p), [116, 151, 71]);
    }

    #[test]
    fn material_ids_edges_and_invalid_hits() {
        let faces = fixture();
        let up = [0, 1, 0];
        let p = [1.0; 3];
        assert_eq!(faces.sample(1, up, p), [240, 240, 255]);
        assert_eq!(faces.sample(3, up, p), [255, 0, 0]);
        assert_eq!(faces.sample(5, up, p), [0, 0, 255]);
        assert_eq!(faces.sample(7, up, p), [0, 255, 0]);
        assert_eq!(faces.sample(0, up, p), INVALID);
        assert_eq!(faces.sample(1, [1, 1, 0], p), INVALID);
        assert_eq!(faces.sample(1, up, [f64::NAN; 3]), INVALID);
    }
}
