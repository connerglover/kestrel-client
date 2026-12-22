//! Generated RGBA values and protocol fixtures only. No game textures.
use super::*;
use kestrel_client::terrain::Terrain;

const ICE: [i32; 3] = [POS[0], POS[1], POS[2] + 1];
const ALPHAS: [u8; 4] = [0, 64, 192, 255];

fn animated_ice(base: &std::path::Path) -> Terrain {
    write_tile(base, "blocks/stone", &[[255, 0, 0]]);
    let path = base.join("assets/minecraft/textures/blocks/ice.png");
    let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 16, 64);
    encoder.set_color(png::ColorType::Rgba);
    let frames: Vec<_> = ALPHAS
        .into_iter()
        .flat_map(|a| [0, 255, 0, a].repeat(256))
        .collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&frames).unwrap();
    writer.finish().unwrap();
    std::fs::write(
        path.with_extension("png.mcmeta"),
        br#"{"animation":{"frametime":1}}"#,
    )
    .unwrap();
    Terrain::load(Some(base), &[]).unwrap()
}

fn edit(play: &mut Session, h: &mut Harness, pos: [i32; 3], state: u16, terrain: &Terrain) {
    let mut body = vec![0x23];
    body.extend(packed(pos));
    body.extend(sized(usize::from(state)));
    assert_eq!(one(play, h, &body), Event::Terrain);
    assert_eq!(play.view().state(pos), Some(state));
    let progress = play
        .present(&mut h.scene, h.gpu.queue(), 32, terrain)
        .unwrap();
    assert_eq!((progress.pending, progress.unmapped_cells), (0, 0));
}

fn resident_pixel(h: &mut Harness) -> [u8; 4] {
    let (pixel, m) = h.frame(0);
    assert_eq!((m.pending, m.uploaded, m.deferred_bytes), (0, 0, 0));
    pixel
}

fn linear(channel: u8) -> f32 {
    let value = f32::from(channel) / 255.;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_server_ice_blends_each_frame_and_reloads_without_mesh_uploads() {
    let tmp = tempfile::tempdir().unwrap();
    let animated = animated_ice(tmp.path());
    let fallback = Terrain::load(None, &[]).unwrap();
    for srgb in [true, false] {
        let mut h = Harness::with_palette(srgb, *animated.palette());
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        one(&mut play, &mut h, JOIN);
        one(&mut play, &mut h, &bulk());
        // The stone is at Z=15. The server puts ice just across the column
        // seam at Z=16, between the stone and the camera.
        edit(&mut play, &mut h, ICE, 79 << 4, &animated);
        let epoch = h.scene.epoch();
        let mut pixels = [h.center(); 4];
        for (tick, pixel) in pixels.iter_mut().enumerate().skip(1) {
            let updated = h
                .scene
                .texture_tick(&epoch, h.gpu.queue(), tick as u64)
                .unwrap();
            assert_eq!(updated, 16);
            *pixel = resident_pixel(&mut h);
        }
        // Use the lit endpoints to isolate alpha from directional shading.
        // Both display targets must blend in linear light.
        assert!(pixels[0][0] > 110 && pixels[3][1] > 110, "{pixels:?}");
        for ([r, g, b, a], alpha) in pixels.into_iter().zip(ALPHAS) {
            let opacity = f32::from(alpha) / 255.;
            assert_eq!([b, a], [0, 255]);
            assert!(
                (linear(r) / linear(pixels[0][0]) - (1. - opacity)).abs() < 0.025
                    && (linear(g) / linear(pixels[3][1]) - opacity).abs() < 0.025,
                "srgb={srgb} alpha={alpha} pixels={pixels:?}"
            );
        }

        // Swap in both directions with no mesh budget. Reload restarts the
        // strip at the first, transparent frame, revealing the same stone.
        play.present(&mut h.scene, h.gpu.queue(), 0, &fallback)
            .unwrap();
        let ice = resident_pixel(&mut h);
        assert!(ice[2] > ice[0] && ice[3] == 255, "{ice:?}");
        play.present(&mut h.scene, h.gpu.queue(), 0, &animated)
            .unwrap();
        assert_eq!(resident_pixel(&mut h), pixels[0]);

        // Changing only the backing to black wool must darken the fallback
        // through the ice. A solid blue placeholder would stay unchanged.
        play.present(&mut h.scene, h.gpu.queue(), 0, &fallback)
            .unwrap();
        assert_eq!(resident_pixel(&mut h), ice);
        edit(&mut play, &mut h, POS, (35 << 4) | 15, &fallback);
        let dark = h.center();
        assert!(dark[0] < ice[0] && dark[2] > dark[0], "{dark:?} vs {ice:?}");
    }
}
