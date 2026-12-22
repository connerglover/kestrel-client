//! Local generated pixels only. The selected files must never change which
//! wire states share a material, including when a pack is removed.
use kestrel_client::terrain::Terrain;
use std::{collections::BTreeSet, fs, path::Path};

fn blocks(root: &Path) -> std::path::PathBuf {
    let dir = root.join("assets/minecraft/textures/blocks");
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn strip(path: &Path, frames: u32) {
    let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), 2, 2 * frames);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels = [0, 127, 128, 255].map(|alpha| [64, 112, 190, alpha]);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels.as_flattened().repeat(frames as usize))
        .unwrap();
}

#[test]
fn alpha_slots_are_distinct_except_for_leaf_decay_flags() {
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut alpha = BTreeSet::new();
    let mut states = vec![20 << 4, 79 << 4];
    states.extend((0..16).map(|color| (95 << 4) | color));
    for (id, count) in [(18, 4), (161, 2)] {
        for species in 0..count {
            let state = (id << 4) | species;
            states.push(state);
            for flags in [4, 8, 12] {
                assert_eq!(terrain.slot(state | flags), terrain.slot(state));
            }
        }
    }
    for state in states {
        let slot = terrain.slot(state).unwrap();
        assert!(
            (1..=254).contains(&slot) && alpha.insert(slot),
            "{state:#06x}"
        );
        let color = terrain.palette()[usize::from(slot)];
        assert_ne!(color, terrain.palette()[0]);
        assert_ne!(color, terrain.palette()[255]);
    }
    assert_eq!(alpha.len(), 24);
    for state in 0..=u16::MAX {
        let slot = terrain.slot(state);
        match (state >> 4, state & 15) {
            (18 | 95, _) | (20 | 79, 0) | (161, 0 | 1 | 4 | 5 | 8 | 9 | 12 | 13) => {
                assert!(slot.is_some_and(|id| alpha.contains(&id)));
            }
            (20 | 79 | 161, _) => assert_eq!(slot, None, "{state:#06x}"),
            _ => assert!(!slot.is_some_and(|id| alpha.contains(&id)), "{state:#06x}"),
        }
    }
}

#[test]
fn alpha_selection_keeps_mesh_ids_and_uses_only_winning_metadata() {
    let root = tempfile::tempdir().unwrap();
    let base = blocks(root.path());
    let top = root.path().join("override");
    let override_dir = blocks(&top);
    fs::write(top.join("pack.mcmeta"), r#"{"pack":{"pack_format":1}}"#).unwrap();
    for name in ["glass", "ice", "glass_red", "leaves_oak"] {
        strip(&base.join(format!("{name}.png")), 1);
    }
    let fallback = Terrain::load(None, &[]).unwrap();
    let original = Terrain::load(Some(root.path()), &[]).unwrap();
    let tile = override_dir.join("leaves_oak.png");
    strip(&tile, 1);
    // Frame 1 does not exist. It must not affect the winning override.
    fs::write(
        base.join("leaves_oak.png.mcmeta"),
        r#"{"animation":{"frames":[1]}}"#,
    )
    .unwrap();
    let reload = || Terrain::load(Some(root.path()), std::slice::from_ref(&top));
    let layered = reload().unwrap();
    assert_eq!(fallback.layer("blocks/leaves_oak"), None);
    assert_eq!(layered.layer("blocks/leaves_oak"), Some(0));
    for key in ["blocks/glass", "blocks/ice", "blocks/glass_red"] {
        assert_eq!(original.layer(key), Some(0));
        assert_eq!(layered.layer(key), Some(1));
    }
    for state in 0..=u16::MAX {
        assert_eq!(original.slot(state), fallback.slot(state), "{state:#06x}");
        assert_eq!(layered.slot(state), fallback.slot(state), "{state:#06x}");
    }
    fs::remove_file(tile).unwrap();
    assert!(reload().is_err());
    fs::remove_file(base.join("leaves_oak.png.mcmeta")).unwrap();
    assert_eq!(reload().unwrap().layer("blocks/leaves_oak"), Some(1));
}

#[test]
fn alpha_materials_share_the_array_budget_and_reject_bad_data() {
    let root = tempfile::tempdir().unwrap();
    let dir = blocks(root.path());
    let load = || Terrain::load(Some(root.path()), &[]);
    for name in ["ice", "glass_red", "leaves_big_oak"] {
        let tile = dir.join(format!("{name}.png"));
        fs::write(&tile, b"bad PNG").unwrap();
        assert!(load().is_err(), "{name}");
        strip(&tile, 1);
        assert!(load().is_ok(), "{name}");
    }

    // Each strip fits by itself. Together they exceed 256 layers including
    // the reserved white layer, even with 2x2 input and no opaque overrides.
    for name in ["ice", "leaves_big_oak"] {
        let tile = dir.join(format!("{name}.png"));
        strip(&tile, 128);
        fs::write(tile.with_extension("png.mcmeta"), r#"{"animation":{}}"#).unwrap();
    }
    assert!(load().is_err());
    strip(&dir.join("ice.png"), 1);
    assert!(load().is_ok());
    strip(&dir.join("leaves_big_oak.png"), 1);
    strip(&dir.join("ice.png"), 128);
    assert!(load().is_ok());
}
