//! Prepare only explicitly requested resources on a trusted worker.
//! A failed selection never changes the active GPU or HUD resources.
use crate::{bitmap::BitmapFont, sprite::SpriteAtlas};
use kestrel_scene::material::Materials;
use kestrel_store::pack::Stack;
use std::{
    error::Error,
    path::{Path, PathBuf},
    sync::Arc,
};

pub struct PreparedResources {
    pub(crate) font: Option<BitmapFont>,
    pub(crate) sprite: Option<Arc<SpriteAtlas>>,
    pub materials: Arc<Materials>,
}

impl PreparedResources {
    /// Block names are relative to assets/minecraft/textures, without the
    /// .png suffix. A missing required block or invalid texture rejects the
    /// whole set. Missing font falls back to the interface face.
    pub fn load(
        base: Option<&Path>,
        overrides: &[PathBuf],
        blocks: &[(u8, &str)],
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Self::with_artwork(base, overrides, blocks, None)
    }

    /// An optional static GUI sheet shares the selection transaction. A missing
    /// sheet leaves the theme active. Invalid artwork aborts the replacement.
    pub fn with_artwork(
        base: Option<&Path>,
        overrides: &[PathBuf],
        blocks: &[(u8, &str)],
        sheet: Option<&str>,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Self::with_cutouts(base, overrides, blocks, sheet, &[])
    }

    /// Only the trusted host chooses which registered block IDs have cutout
    /// geometry. Unlisted tiles retain the strict opaque decode policy.
    pub fn with_cutouts(
        base: Option<&Path>,
        overrides: &[PathBuf],
        blocks: &[(u8, &str)],
        sheet: Option<&str>,
        cutouts: &[u8],
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Self::with_alpha(base, overrides, blocks, sheet, cutouts, &[])
    }

    /// The host selects material coverage independently of pack metadata.
    pub fn with_alpha(
        base: Option<&Path>,
        overrides: &[PathBuf],
        blocks: &[(u8, &str)],
        sheet: Option<&str>,
        cutouts: &[u8],
        blended: &[u8],
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        if blocks.len() > 255 {
            return Err("Too many material bindings".into());
        }
        let mut seen = [false; 256];
        let mut stack = Stack::open(base, overrides)?;
        let mut encoded = Vec::with_capacity(blocks.len());
        let mut budget = 32usize << 20;
        for &(id, key) in blocks {
            if id == 0 || std::mem::replace(&mut seen[id as usize], true) {
                return Err("Duplicate or empty material binding".into());
            }
            let tile = stack
                .texture("minecraft", key)?
                .ok_or_else(|| format!("Missing texture {key}"))?;
            budget = budget
                .checked_sub(tile.bytes.len() + tile.metadata.as_ref().map_or(0, Vec::len))
                .ok_or("Material inputs exceed 32 MiB")?;
            encoded.push((id, tile));
        }
        let materials = Arc::new(Materials::decode_with_alpha(
            encoded
                .iter()
                .map(|(id, tile)| (*id, tile.bytes.as_slice(), tile.metadata.as_deref())),
            cutouts,
            blended,
        )?);
        drop(encoded);
        let font = stack
            .texture("minecraft", "font/ascii")?
            .map(|file| BitmapFont::decode(&file.bytes))
            .transpose()?;
        let sprite = if let Some(key) = sheet
            && let Some(tex) = stack.texture("minecraft", key)?
        {
            if tex.metadata.is_some() {
                return Err("GUI sheet metadata is not supported".into());
            }
            Some(Arc::new(SpriteAtlas::decode(&tex.bytes)?))
        } else {
            None
        };
        Ok(Self {
            font,
            materials,
            sprite,
        })
    }

    pub fn into_font(self) -> Option<BitmapFont> {
        self.font
    }
}
