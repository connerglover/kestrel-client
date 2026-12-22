//! Authored leaf masks in front of a stone face across a column boundary.
use super::*;
use kestrel_client::terrain::Terrain;

#[test]
#[ignore = "requires wgpu"]
fn gpu_oak_cutout_reveals_stone_and_retains_tint_across_decay_flags() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    write_tile(base, "blocks/stone", &[[0, 0, 255]]);
    let path = base.join("assets/minecraft/textures/blocks/leaves_oak.png");
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 1, 4);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    // White exposes the host tint. Include both sides of the 50% threshold.
    let frames = [0, 255, 127, 128].map(|alpha| [255, 255, 255, alpha]);
    writer.write_image_data(frames.as_flattened()).unwrap();
    writer.finish().unwrap();
    std::fs::write(
        path.with_extension("png.mcmeta"),
        br#"{"animation":{"frametime":1}}"#,
    )
    .unwrap();
    let terrain = Terrain::load(Some(base), &[]).unwrap();
    assert_eq!(terrain.layer("blocks/leaves_oak"), Some(0));
    let front = [POS[0], POS[1], POS[2] + 1];
    for srgb in [true, false] {
        let mut h = Harness::with_palette(srgb, *terrain.palette());
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        one(&mut play, &mut h, JOIN);
        one(&mut play, &mut h, &bulk());
        play.present(&mut h.scene, h.gpu.queue(), 32, &terrain)
            .unwrap();
        let stone = h.center();
        assert!(matches!(stone, [0, 0, 111..=255, 255]), "{stone:?}");
        let epoch = h.scene.epoch();
        let mut opaque = None;
        for (pass, state) in [18_u16 << 4, (18 << 4) | 12, (161 << 4) | 2]
            .into_iter()
            .enumerate()
        {
            let mut change = vec![0x23];
            change.extend(packed(front));
            change.extend(sized(usize::from(state)));
            assert_eq!(one(&mut play, &mut h, &change), Event::Terrain);
            assert_eq!(play.view().state(front), Some(state));
            let progress = play
                .present(&mut h.scene, h.gpu.queue(), 32, &terrain)
                .unwrap();
            assert_eq!(progress.pending, 0);
            let pixel = h.center();
            if pass == 2 {
                // The second leaves ID only defines two species.
                assert_eq!(progress.unmapped_cells, 1);
                assert!(matches!(pixel, [111..=255, 0, 111..=255, 255]), "{pixel:?}");
                continue;
            }
            assert_eq!(progress.unmapped_cells, 0);
            for (frame, covered) in [false, true, false, true].into_iter().enumerate() {
                let tick = (pass * 4 + frame) as u64;
                h.scene.texture_tick(&epoch, h.gpu.queue(), tick).unwrap();
                let (pixel, metrics) = h.frame(0);
                assert_eq!((metrics.pending, metrics.uploaded), (0, 0));
                if covered {
                    let [r, g, b, a] = pixel;
                    assert!(g > r && g > b && r > 0 && b > 0 && a == 255, "{pixel:?}");
                    assert_eq!(*opaque.get_or_insert(pixel), pixel);
                } else {
                    assert_eq!(pixel, stone, "sRGB={srgb} state={state} tick={tick}");
                }
            }
        }
    }
}
