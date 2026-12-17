//! Stable mapping from wire states to opaque scene materials. Resolve local
//! files once on the host, never on the network or render hot path.
use crate::blocks::BLOCKS;
use kestrel_scene::{Palette, material::Materials};
use kestrel_store::{Error, Result, pack::Stack};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct Terrain {
    slots: Box<[u8]>,
    palette: Palette,
    layers: BTreeMap<&'static str, usize>,
    pub(crate) materials: Arc<Materials>,
}

impl Terrain {
    /// Highest priority first. Missing textures use original flat colors.
    /// Invalid selected files reject the entire candidate before GPU upload.
    pub fn load(base: Option<&Path>, overrides: &[PathBuf]) -> Result<Self> {
        let mut stack = Stack::open(base, overrides)?;
        let mut slots = vec![0; 1 << 16].into_boxed_slice();
        let mut palette = [[0; 4]; 256];
        palette[255] = [255, 0, 255, 255];
        let mut ids = BTreeMap::new();
        // Reserve all sides first so a shared end (e.g. dirt) takes its
        // own block's color. Slot assignments never depend on pack contents.
        for block in BLOCKS {
            register(&mut ids, &mut palette, block.side, block.color)?;
            let state = (block.id << 4) | u16::from(block.meta);
            slots[usize::from(state)] = ids[block.side];
        }
        for block in BLOCKS {
            for key in [block.top, block.bottom] {
                register(&mut ids, &mut palette, key, block.color)?;
            }
        }
        let mut layers = BTreeMap::new();
        let mut input = Vec::new();
        let mut remaining = 32usize * 1024 * 1024;
        for (&key, &id) in &ids {
            if let Some(tile) = stack.texture("minecraft", key)? {
                let size = tile.bytes.len() + tile.metadata.as_ref().map_or(0, Vec::len);
                remaining = remaining.checked_sub(size).ok_or(Error::TooLarge)?;
                layers.insert(key, tile.layer);
                input.push((id, tile));
            }
        }
        let mut materials = Materials::decode_pack(
            input
                .iter()
                .map(|(id, tile)| (*id, tile.bytes.as_slice(), tile.metadata.as_deref())),
        )?;
        for block in BLOCKS {
            materials.set_faces(ids[block.side], ids[block.top], ids[block.bottom])?;
        }
        for (&key, &id) in &ids {
            let [r, g, b, _] = palette[usize::from(id)];
            // Grass uses a fixed tint until biome color lookup is available.
            let tint = if key == "blocks/grass_top" || !layers.contains_key(key) {
                [r, g, b]
            } else {
                [255; 3]
            };
            materials.set_tint(id, tint);
        }
        materials.set_tint(255, [255, 0, 255]);
        Ok(Self {
            slots,
            palette,
            layers,
            materials: Arc::new(materials),
        })
    }

    /// Full 12-bit ID and 4-bit variant. Air and unsupported states have no slot.
    pub fn slot(&self, state: u16) -> Option<u8> {
        let id = self.slots[usize::from(state)];
        (id != 0).then_some(id)
    }

    /// Opaque fallback colors for scene construction and falling objects.
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// Zero-based source priority for a selected texture, without local paths.
    pub fn layer(&self, key: &str) -> Option<usize> {
        self.layers.get(key).copied()
    }
}

fn register(
    ids: &mut BTreeMap<&'static str, u8>,
    palette: &mut Palette,
    key: &'static str,
    color: [u8; 3],
) -> Result<()> {
    if !ids.contains_key(key) {
        if ids.len() >= 254 {
            return Err(Error::TooLarge);
        }
        let slot = (ids.len() + 1) as u8;
        ids.insert(key, slot);
        let [r, g, b] = if key == "blocks/grass_top" {
            [128, 190, 86]
        } else {
            color
        };
        palette[usize::from(slot)] = [r, g, b, 255];
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn shared_side_materials_agree_on_faces_and_color() {
    let mut seen = BTreeMap::new();
    for block in BLOCKS {
        let style = (block.top, block.bottom, block.color);
        if let Some(previous) = seen.insert(block.side, style) {
            assert_eq!(previous, style, "{}", block.side);
        }
    }
}
