//! Stable mapping from wire states to host-approved scene materials. Resolve local
//! files once on the host, never on the network or render hot path.
use crate::{
    blocks::{BLOCKS, Surface, alpha_states},
    resource_update::{Rejected, Ticket},
};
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

impl Ticket {
    /// Resolve a local selection on a worker and queue it for the next frame.
    /// Cancellation stops subsequent lookups, but cannot interrupt an in-flight
    /// filesystem read or decode. Completion always rechecks the ticket.
    pub fn load_terrain(
        self,
        base: Option<&Path>,
        overrides: &[PathBuf],
    ) -> std::result::Result<(), Rejected> {
        let candidate = Terrain::load_checked(base, overrides, || {
            // A retired ticket cannot become current again. complete() reports
            // the actual rejection without exposing local loader errors.
            self.check_current().map_err(|_| Error::Conflict)
        });
        self.complete(candidate)
    }
}

impl Terrain {
    /// Highest priority first. Missing textures use original flat colors.
    /// Invalid selected files reject the entire candidate before GPU upload.
    pub fn load(base: Option<&Path>, overrides: &[PathBuf]) -> Result<Self> {
        Self::load_checked(base, overrides, || Ok(()))
    }

    fn load_checked(
        base: Option<&Path>,
        overrides: &[PathBuf],
        mut check: impl FnMut() -> Result<()>,
    ) -> Result<Self> {
        check()?;
        let mut stack = Stack::open_checked(base, overrides, &mut check)?;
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
        // Append only after all legacy face IDs. Decay flags alias a single
        // species texture and therefore a single coverage entry.
        let mut alpha = BTreeMap::new();
        for (state, key, color, kind) in alpha_states() {
            register(&mut ids, &mut palette, key, color)?;
            let id = ids[key];
            slots[usize::from(state)] = id;
            alpha.insert(id, kind);
        }
        let mut layers = BTreeMap::new();
        let mut masks = Vec::new();
        let mut input = Vec::new();
        let mut remaining = 32usize * 1024 * 1024;
        for (&key, &id) in &ids {
            check()?;
            if let Some(tile) = stack.texture("minecraft", key)? {
                let size = tile.bytes.len() + tile.metadata.as_ref().map_or(0, Vec::len);
                remaining = remaining.checked_sub(size).ok_or(Error::TooLarge)?;
                layers.insert(key, tile.layer);
                input.push((id, tile));
            } else if let Some(kind) = alpha.get(&id) {
                masks.push((id, kind.mask()));
            }
        }
        drop(stack);
        check()?;
        let (cutouts, blended): (Vec<_>, Vec<_>) = alpha
            .keys()
            .copied()
            .partition(|id| alpha[id] == Surface::Leaves);
        let mut materials = Materials::decode_with_masks(
            input
                .iter()
                .map(|(id, tile)| (*id, tile.bytes.as_slice(), tile.metadata.as_deref())),
            &cutouts,
            &blended,
            &masks,
        )?;
        for block in BLOCKS {
            materials.set_faces(ids[block.side], ids[block.top], ids[block.bottom])?;
        }
        for (&key, &id) in &ids {
            let [r, g, b, _] = palette[usize::from(id)];
            // Grass and leaves use fixed tints until biome colors are available.
            let tint = if key == "blocks/grass_top"
                || alpha.get(&id) == Some(&Surface::Leaves)
                || !layers.contains_key(key)
            {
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

#[cfg(test)]
#[test]
fn cancellation_between_texture_lookups_stops_before_decode() {
    let root = tempfile::tempdir().unwrap();
    let blocks = root.path().join("assets/minecraft/textures/blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    // A full pass would reach the PNG decoder and fail on this tile.
    std::fs::write(blocks.join("bedrock.png"), b"invalid PNG").unwrap();
    let (sender, mut receiver) = crate::resource_update::channel();
    let ticket = sender.begin().unwrap();
    let mut checks = 0;
    let candidate = Terrain::load_checked(Some(root.path()), &[], || {
        checks += 1;
        if checks == 4 {
            // Stack opened and first lookup returned. Withdraw the request
            // deterministically without races or wall-clock assumptions.
            ticket.cancellation().cancel().unwrap();
        }
        ticket.check_current().map_err(|_| Error::Conflict)
    });
    assert_eq!(checks, 4);
    assert!(matches!(candidate, Err(Error::Conflict)));
    assert_eq!(ticket.complete(candidate), Err(Rejected::Superseded));
    assert!(receiver.try_take().is_none());
    // The same input without cancellation reaches the invalid PNG.
    assert_eq!(
        sender.begin().unwrap().load_terrain(Some(root.path()), &[]),
        Err(Rejected::Load)
    );
    assert!(receiver.try_take().is_none());
    sender.begin().unwrap().load_terrain(None, &[]).unwrap();
    assert!(receiver.try_take().is_some());
}
