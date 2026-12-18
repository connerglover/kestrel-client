use kestrel_client::{
    resource_update::{Rejected, channel},
    terrain::Terrain,
};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

fn texture_path(root: &Path, name: &str) -> PathBuf {
    let path = root.join(format!("assets/minecraft/textures/blocks/{name}.png"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

fn texture(root: &Path, name: &str, rgba: [u8; 4]) {
    let file = File::create(texture_path(root, name)).unwrap();
    let mut encoder = png::Encoder::new(file, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba.repeat(4))
        .unwrap();
}

fn pack(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir(&path).unwrap();
    fs::write(
        path.join("pack.mcmeta"),
        r#"{"pack":{"pack_format":1,"description":"Synthetic terrain test"}}"#,
    )
    .unwrap();
    path
}

#[test]
fn full_state_keys_are_stable_and_distinct() {
    let root = tempfile::tempdir().unwrap();
    texture(root.path(), "stone", [32, 67, 102, 255]);
    let fallback = Terrain::load(None, &[]).unwrap();
    let textured = Terrain::load(Some(root.path()), &[]).unwrap();

    // Oak log and stone share the same low byte in the protocol state key.
    let mut states = vec![1 << 4, (1 << 4) | 1, 17 << 4, 162 << 4, 179 << 4];
    states.extend((0..16).map(|meta| (35 << 4) | meta));
    let mut slots = BTreeSet::new();
    for state in states {
        let slot = fallback.slot(state).unwrap();
        assert_ne!(slot, 0, "{state:#06x}");
        assert!(slots.insert(slot), "{state:#06x}");
        assert_eq!(textured.slot(state), Some(slot));
    }

    for state in [0, (17 << 4) | 4, 257 << 4, u16::MAX] {
        assert_eq!(textured.slot(state), None, "{state:#06x}");
    }
}

#[test]
fn missing_textures_fall_back_and_local_layers_have_declared_precedence() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("base");
    let top = pack(root.path(), "top");
    let lower = pack(root.path(), "lower");
    texture(&base, "stone", [30, 31, 32, 255]);
    texture(&base, "grass_top", [33, 88, 34, 255]);
    texture(&lower, "stone", [80, 81, 82, 255]);
    texture(&lower, "dirt", [102, 78, 52, 255]);
    texture(&top, "stone", [140, 141, 142, 255]);

    let terrain = Terrain::load(Some(&base), &[top, lower]).unwrap();
    assert_eq!(terrain.layer("blocks/stone"), Some(0));
    assert_eq!(terrain.layer("blocks/dirt"), Some(1));
    assert_eq!(terrain.layer("blocks/grass_top"), Some(2));
    assert_eq!(terrain.layer("blocks/cobblestone"), None);
    let cobblestone = usize::from(terrain.slot(4 << 4).unwrap());
    assert_eq!(terrain.palette()[cobblestone][3], 255);
    assert_ne!(terrain.palette()[cobblestone], terrain.palette()[255]);
}

#[test]
fn selected_corrupt_or_translucent_texture_rejects_reload() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("base");
    let top = pack(root.path(), "top");
    texture(&base, "stone", [30, 31, 32, 255]);

    let overrides = std::slice::from_ref(&top);
    assert!(Terrain::load(Some(&base), overrides).is_ok());
    fs::write(texture_path(&top, "stone"), b"not a PNG").unwrap();
    assert!(Terrain::load(Some(&base), overrides).is_err());
    texture(&top, "stone", [100, 101, 102, 254]);
    assert!(Terrain::load(Some(&base), overrides).is_err());
    texture(&top, "stone", [100, 101, 102, 255]);
    assert!(Terrain::load(Some(&base), overrides).is_ok());
}

#[test]
fn worker_rejects_broken_or_unavailable_layer_then_recovers_with_fresh_selection() {
    let root = tempfile::tempdir().unwrap();
    let top = pack(root.path(), "top");
    let lower = pack(root.path(), "lower");
    texture(&top, "stone", [140, 141, 142, 255]);
    texture(&lower, "dirt", [30, 31, 32, 255]);
    texture(&lower, "stone", [80, 81, 82, 255]);
    let sidecar = texture_path(&lower, "stone").with_extension("png.mcmeta");
    fs::write(&sidecar, r#"{"animation":{"frames":[1]}}"#).unwrap();

    let (sender, receiver) = channel();
    let stack = [top, lower];
    // The chosen PNG only inherits metadata from its own layer.
    let installed = Terrain::load(None, &stack).unwrap();
    assert_eq!(installed.layer("blocks/stone"), Some(0));
    assert_eq!(installed.layer("blocks/dirt"), Some(1));
    let stale = sender.begin().unwrap();
    fs::remove_file(texture_path(&stack[0], "stone")).unwrap();
    let reload = || sender.begin().unwrap().load_terrain(None, &stack);
    assert_eq!(reload(), Err(Rejected::Load));
    assert_eq!(stale.load_terrain(None, &[]), Err(Rejected::Superseded));

    fs::remove_file(sidecar).unwrap();
    let detached = root.path().join("detached");
    fs::rename(&stack[1], &detached).unwrap();
    assert_eq!(reload(), Err(Rejected::Load));
    assert_eq!(installed.layer("blocks/stone"), Some(0));
    assert_eq!(installed.layer("blocks/dirt"), Some(1));
    fs::rename(detached, &stack[1]).unwrap();
    assert_eq!(reload(), Ok(()));
    let repaired = Terrain::load(None, &stack).unwrap();
    assert_eq!(repaired.layer("blocks/stone"), Some(1));
    assert_eq!(repaired.slot(1 << 4), installed.slot(1 << 4));
    let late = sender.begin().unwrap();
    drop(receiver);
    assert_eq!(late.load_terrain(None, &stack), Err(Rejected::Closed));
}
