//! Folder base with ZIP overrides. All swatches are generated in memory.
use kestrel_client::{
    resource_update::{Rejected, channel},
    terrain::Terrain,
};
use std::{fs, path::Path};

const BLOCKS: &str = "assets/minecraft/textures/blocks";
const PACK: &[u8] = br#"{"pack":{"pack_format":1,"description":"Alpha test"}}"#;
const ANIMATION: &[u8] = br#"{"animation":{"frames":[1,0],"frametime":2}}"#;

fn swatch(alpha: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, alpha.len() as u32);
    encoder.set_color(png::ColorType::Rgba);
    let rgba: Vec<u8> = alpha.iter().flat_map(|&a| [24, 120, 210, a]).collect();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
    bytes
}

// Tiny stored ZIP32 fixtures. The store crate's ZIP writer is private to its tests.
fn pack(path: &Path, files: &[(&str, &[u8])]) {
    let mut bytes = Vec::new();
    let mut directory = Vec::new();
    let tiles = files
        .iter()
        .map(|&(name, data)| (format!("{BLOCKS}/{name}"), data));
    for (name, data) in std::iter::once(("pack.mcmeta".to_owned(), PACK)).chain(tiles) {
        let offset = bytes.len() as u32;
        let mut crc = flate2::Crc::new();
        crc.update(data);
        // The local and central records share version, flags, method, DOS
        // time/date, checksum, sizes, name length and zero extra field length.
        let mut fields = vec![20, 0, 0, 0, 0, 0, 0, 0, 33, 40];
        fields.extend(crc.sum().to_le_bytes());
        fields.extend((data.len() as u32).to_le_bytes().repeat(2));
        fields.extend((name.len() as u16).to_le_bytes());
        fields.extend([0; 2]);
        bytes.extend(b"PK\x03\x04");
        bytes.extend(&fields);
        bytes.extend(name.as_bytes());
        bytes.extend(data);
        directory.extend(b"PK\x01\x02\x14\0");
        directory.extend(fields);
        directory.extend([0; 10]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let start = bytes.len() as u32;
    bytes.extend(&directory);
    bytes.extend(b"PK\x05\x06\0\0\0\0");
    bytes.extend((files.len() as u16 + 1).to_le_bytes().repeat(2));
    bytes.extend((directory.len() as u32).to_le_bytes());
    bytes.extend(start.to_le_bytes());
    bytes.extend([0; 2]);
    fs::write(path, bytes).unwrap();
}

#[test]
fn alpha_tiles_and_animation_sidecars_resolve_in_the_same_layer() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("base");
    fs::create_dir_all(base.join(BLOCKS)).unwrap();
    fs::write(base.join(BLOCKS).join("ice.png"), swatch(&[80])).unwrap();
    let mut layers = [root.path().join("top.zip"), root.path().join("lower.zip")];
    pack(
        &layers[0],
        &[
            ("glass.png", &swatch(&[45])),
            ("glass_red.png", &swatch(&[180])),
            // Unattached metadata must never invalidate a lower PNG.
            ("leaves_oak.png.mcmeta", b"{"),
        ],
    );
    pack(
        &layers[1],
        &[
            ("glass.png", &swatch(&[10, 110])),
            ("glass.png.mcmeta", ANIMATION),
            ("leaves_oak.png", &swatch(&[0, 255])),
            ("leaves_oak.png.mcmeta", ANIMATION),
        ],
    );
    let first = Terrain::load(Some(&base), &layers).unwrap();
    // The lower animation references frame one, which the top glass lacks.
    assert_eq!(first.layer("blocks/glass"), Some(0));
    assert_eq!(first.layer("blocks/glass_red"), Some(0));
    assert_eq!(first.layer("blocks/leaves_oak"), Some(1));
    assert_eq!(first.layer("blocks/ice"), Some(2));
    layers.reverse();
    let reversed = Terrain::load(Some(&base), &layers).unwrap();
    assert_eq!(reversed.layer("blocks/glass"), Some(0));
    assert_eq!(reversed.layer("blocks/glass_red"), Some(1));
    assert_eq!(reversed.layer("blocks/leaves_oak"), Some(0));
    assert_eq!(reversed.layer("blocks/ice"), Some(2));
    for state in [20 << 4, (95 << 4) | 14, 18 << 4, 79 << 4] {
        assert_eq!(reversed.slot(state), Some(first.slot(state).unwrap()));
    }
}

#[test]
fn rejected_or_cancelled_alpha_zip_cannot_publish_over_the_next_selection() {
    let root = tempfile::tempdir().unwrap();
    let layers = [root.path().join("top.zip"), root.path().join("lower.zip")];
    let strip = swatch(&[64, 128]);
    let valid = [
        ("glass.png", strip.as_slice()),
        ("glass.png.mcmeta", ANIMATION),
    ];
    pack(&layers[1], &valid);
    let (sender, _receiver) = channel();
    let old = sender.begin().unwrap();
    let decoded = Terrain::load(None, &layers[1..]).unwrap();
    // The lower strip has valid metadata, but cannot repair a selected override.
    pack(&layers[0], &[("glass.png", &strip)]);
    let reload = || sender.begin().unwrap().load_terrain(None, &layers);
    assert_eq!(reload(), Err(Rejected::Load));
    assert_eq!(old.complete(Ok(decoded)), Err(Rejected::Superseded));
    pack(
        &layers[0],
        &[("glass.png", &strip), ("glass.png.mcmeta", b"{")],
    );
    assert_eq!(reload(), Err(Rejected::Load));
    pack(&layers[0], &[("glass.png", b"bad tile")]);
    assert_eq!(reload(), Err(Rejected::Load));
    pack(&layers[0], &valid);
    let ticket = sender.begin().unwrap();
    let cancel = ticket.cancellation();
    ticket.load_terrain(None, &layers).unwrap();
    cancel.clone().cancel().unwrap();
    assert_eq!(reload(), Ok(()));
    assert_eq!(cancel.cancel(), Err(Rejected::Superseded));
}
