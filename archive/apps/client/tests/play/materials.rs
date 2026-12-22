use super::*;
use kestrel_client::terrain::Terrain;
use std::f32::consts::{FRAC_PI_2, PI};

#[test]
#[ignore = "requires wgpu"]
fn gpu_grass_faces_follow_received_state_and_animation_without_remeshing() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path();
    write_tile(base, "blocks/grass_side", &[[255, 0, 0]]);
    write_tile(base, "blocks/dirt", &[[0, 0, 255]]);
    write_tile(base, "blocks/grass_top", &[[0, 255, 0], [255, 255, 0]]);
    std::fs::write(
        base.join("assets/minecraft/textures/blocks/grass_top.png.mcmeta"),
        br#"{"animation":{"frametime":1}}"#,
    )
    .unwrap();
    let terrain = Terrain::load(Some(base), &[]).unwrap();

    let fallback = Terrain::load(None, &[]).unwrap();
    for srgb in [true, false] {
        let mut h = Harness::with_palette(srgb, *terrain.palette());
        let mut stale = Session::new(&mut h.scene, Framing::default());
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        one(&mut play, &mut h, JOIN);
        let mut columns = bulk();
        // Bulk header and two column descriptors precede the first section.
        // Give every neighbor full sky light, including across the +Z seam.
        let sky = 3 + 2 * 10 + 8192 + 2048;
        columns[sky..sky + 2048].fill(255);
        one(&mut play, &mut h, &columns);
        let grass = [&[0x23][..], &packed(POS), &[2 << 4]].concat();
        assert_eq!(one(&mut play, &mut h, &grass), Event::Terrain);
        let progress = play
            .present(&mut h.scene, h.gpu.queue(), 32, &terrain)
            .unwrap();
        assert_eq!((progress.pending, progress.unmapped_cells), (0, 0));
        h.center();

        let epoch = h.scene.epoch();
        for (tick, top) in [
            (0, [false, true, false]),
            (1, [true, true, false]),
            (2, [false, true, false]),
        ] {
            let bytes = h.scene.texture_tick(&epoch, h.gpu.queue(), tick).unwrap();
            assert_eq!(bytes, if tick == 0 { 0 } else { 16 });
            let side = [true, false, false];
            for (offset, yaw, pitch, expected) in [
                ([0., 0., 3.], 0., 0., side),
                ([0., 0., -3.], PI, 0., side),
                ([3., 0., 0.], -FRAC_PI_2, 0., side),
                ([-3., 0., 0.], FRAC_PI_2, 0., side),
                ([0., 3., 0.], 0., -FRAC_PI_2, top),
                ([0., -3., 0.], 0., FRAC_PI_2, [false, false, true]),
            ] {
                h.camera.eye = std::array::from_fn(|i| f64::from(POS[i]) + 0.5 + offset[i]);
                h.camera.yaw = yaw;
                h.camera.pitch = pitch;
                let (pixel, metrics) = h.frame(0);
                assert_eq!((metrics.pending, metrics.uploaded), (0, 0));
                // Directional light scales the active channels but cannot add any.
                for (value, active) in pixel.into_iter().zip(expected) {
                    assert!(
                        if active { value > 110 } else { value == 0 },
                        "sRGB={srgb} tick={tick} offset={offset:?} pixel={pixel:?} expected={expected:?}"
                    );
                }
            }
        }

        // Keep the camera below the same cube. The blue dirt texture should
        // switch to a shaded brown fallback and back without uploading a mesh.
        let textured = h.frame(0).0;
        assert!(textured[2] > 110 && textured[0] == 0 && textured[1] == 0);
        play.present(&mut h.scene, h.gpu.queue(), 0, &fallback)
            .unwrap();
        let ([r, g, b, a], metrics) = h.frame(0);
        assert_eq!((metrics.pending, metrics.uploaded), (0, 0));
        assert!(r > g && g > b && b > 0 && a == 255, "{:?}", [r, g, b, a]);
        play.present(&mut h.scene, h.gpu.queue(), 0, &terrain)
            .unwrap();
        let (restored, metrics) = h.frame(0);
        assert_eq!((metrics.pending, metrics.uploaded), (0, 0));
        assert_eq!(restored, textured);

        assert!(matches!(
            play.publish(&mut h.scene, 0, material, &h.palette),
            Err(Error::Phase)
        ));

        assert!(matches!(
            stale.present(&mut h.scene, h.gpu.queue(), 0, &fallback),
            Err(Error::Presentation(session::Error::WrongSession))
        ));
        assert!(h.scene.is_current(&epoch));
        assert_eq!(h.frame(0).0, textured);
        let mut custom = Session::new(&mut h.scene, Framing::default());
        custom
            .publish(&mut h.scene, 0, material, &h.palette)
            .unwrap();
        assert!(matches!(
            custom.present(&mut h.scene, h.gpu.queue(), 0, &terrain),
            Err(Error::Phase)
        ));
    }
}
