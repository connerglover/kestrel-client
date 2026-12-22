//! A retained mesh must address the same materials after a local pack change.
use kestrel_client::terrain::Terrain;
use std::{collections::BTreeSet, fs};

// The d733fbd catalog allocated opaque side slots in state order. Metadata
// starts at zero for every entry. Slots 98 through 118 are top/bottom tiles.
fn opaque_variants(id: u16) -> u16 {
    const SINGLE: &[u16] = &[
        2, 4, 7, 13, 14, 15, 16, 21, 22, 25, 41, 42, 45, 46, 47, 48, 49, 56, 57, 73, 74, 80, 82,
        87, 89, 103, 110, 112, 121, 123, 124, 129, 133, 152, 153, 169, 170, 172, 173, 174,
    ];
    match id {
        1 => 7,
        5 => 6,
        35 => 16,
        17 | 98 => 4,
        3 | 24 | 155 | 168 | 179 => 3,
        12 | 19 | 162 => 2,
        _ if SINGLE.contains(&id) => 1,
        _ => 0,
    }
}

#[test]
fn all_wire_states_retain_their_slots_across_pack_selection() {
    let root = tempfile::tempdir().unwrap();
    let blocks = root.path().join("assets/minecraft/textures/blocks");
    fs::create_dir_all(&blocks).unwrap();
    fs::write(
        root.path().join("pack.mcmeta"),
        r#"{"pack":{"pack_format":1,"description":"Catalog test"}}"#,
    )
    .unwrap();
    let tiles = ["stone", "grass_top", "leaves_oak", "glass_red", "ice"];
    for name in tiles {
        let file = fs::File::create(blocks.join(format!("{name}.png"))).unwrap();
        let mut png = png::Encoder::new(file, 1, 1);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .unwrap()
            .write_image_data(&[10, 20, 30, 255])
            .unwrap();
    }
    let fallback = Terrain::load(None, &[]).unwrap();
    let packed = Terrain::load(None, &[root.path().to_owned()]).unwrap();
    for name in tiles {
        assert_eq!(packed.layer(&format!("blocks/{name}")), Some(0));
    }

    let mut opaque = 0;
    let mut side = 0;
    let mut alpha = 0;
    let mut distinct = BTreeSet::new();
    for word in 0..=u16::MAX {
        let (id, meta) = (word >> 4, word & 15);
        let slot = fallback.slot(word);
        assert_eq!(packed.slot(word), slot, "pack remapped {id}:{meta}");
        if meta < opaque_variants(id) {
            opaque += 1;
            // Both redstone ore IDs share the side allocated for 73:0.
            if id != 74 {
                side += 1;
            }
            assert_eq!(slot, Some(side), "opaque slot for {id}:{meta}");
        } else if matches!(
            (id, meta),
            (20 | 79, 0) | (95 | 18, _) | (161, 0 | 1 | 4 | 5 | 8 | 9 | 12 | 13)
        ) {
            alpha += 1;
            let slot = slot.unwrap_or_else(|| panic!("missing slot for {id}:{meta}"));
            assert!((119..=254).contains(&slot), "reserved slot for {id}:{meta}");
            if matches!(id, 18 | 161) && meta >= 4 {
                // Decay bits change the wire state, never the species.
                assert_eq!(Some(slot), fallback.slot(word & !12), "leaf {id}:{meta}");
            } else {
                assert!(distinct.insert(slot), "unexpected alias for {id}:{meta}");
            }
        } else {
            assert_eq!(slot, None, "unexpected material for {id}:{meta}");
        }
    }
    assert_eq!((opaque, side, alpha, distinct.len()), (98, 97, 42, 24));
}
