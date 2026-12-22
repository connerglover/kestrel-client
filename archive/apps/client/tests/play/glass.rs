//! Authored flat colors and packet bodies. No game files or live connection.
use super::*;
use kestrel_client::terrain::Terrain;

fn rgba(base: &std::path::Path, name: &str, color: [u8; 4]) {
    let path = base.join(format!("assets/minecraft/textures/blocks/{name}.png"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut png = png::Encoder::new(std::fs::File::create(path).unwrap(), 2, 2);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header().unwrap();
    writer.write_image_data(&color.repeat(4)).unwrap();
    writer.finish().unwrap();
}

fn linear(byte: u8) -> f32 {
    let v = f32::from(byte) / 255.;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_server_glass_blends_over_stone_across_a_column_seam() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    rgba(root, "stone", [0, 0, 255, 255]);
    rgba(root, "glass", [0, 255, 0, 64]);
    rgba(root, "glass_red", [255, 0, 0, 192]);
    let terrain = Terrain::load(Some(root), &[]).unwrap();

    // Even with glass in the pack, an otherwise opaque wall must reject
    // fractional alpha. A failed replacement cannot modify the accepted one.
    rgba(root, "stone", [0, 0, 255, 254]);
    assert!(Terrain::load(Some(root), &[]).is_err());

    for srgb in [true, false] {
        let mut h = Harness::with_palette(srgb, *terrain.palette());
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        one(&mut play, &mut h, JOIN);
        one(&mut play, &mut h, &bulk());
        // The bulk fixture has stone at Z=15. Both +Z faces sample the
        // second column's full skylight, so the blue reference measures
        // the directional shading shared by the two primary colors.
        let mut sample = |front: usize| {
            let [x, y, z] = POS;
            let mut change = vec![0x23];
            change.extend(packed([x, y, z + 1]));
            change.extend(sized(front));
            assert_eq!(one(&mut play, &mut h, &change), Event::Terrain);
            let progress = play
                .present(&mut h.scene, h.gpu.queue(), 32, &terrain)
                .unwrap();
            assert_eq!((progress.pending, progress.unmapped_cells), (0, 0));
            let pixel = h.center();
            let (repeat, metrics) = h.frame(0);
            assert_eq!(repeat, pixel);
            assert_eq!(metrics.geometry.blended_draws, usize::from(front != 0));
            pixel
        };
        let stone = sample(0);
        assert!(
            matches!(stone, [0, 0, blue, 255] if blue > 110),
            "{stone:?}"
        );
        let light = linear(stone[2]);
        for (state, weights) in [(20 << 4, [0, 64, 191]), ((95 << 4) | 14, [192, 0, 63])] {
            let pixel = sample(state);
            assert_eq!(pixel[3], 255);
            for (value, weight) in pixel.into_iter().zip(weights) {
                let observed = linear(value) / light;
                let expected = weight as f32 / 255.;
                assert!(
                    (observed - expected).abs() < 0.025,
                    "sRGB={srgb} state={state:#x} stone={stone:?} blended={pixel:?} weights={weights:?}"
                );
            }
        }
        assert_eq!(sample(0), stone);
    }
}
