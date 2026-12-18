use super::*;
use kestrel_client::terrain::Terrain;

const ACTOR: u8 = 9;

fn spawn(kind: Option<u8>, z: i32) -> Vec<u8> {
    let mut packet = match kind {
        Some(kind) => vec![0x0f, ACTOR, kind],
        None => vec![0x0c, ACTOR],
    };
    if kind.is_none() {
        packet.extend([1; 16]);
    }
    for coord in [-272i32, 128, z * 32] {
        packet.extend(coord.to_be_bytes());
    }
    packet.extend([0, 0]); // Body yaw and pitch
    if kind.is_some() {
        packet.extend([0; 7]); // Head yaw and velocity
    } else {
        packet.extend([0; 2]); // Held item
    }
    packet.push(127);
    packet
}

fn teleport(z: i32) -> Vec<u8> {
    let mut packet = vec![0x18, ACTOR];
    for coord in [-272i32, 128, z * 32] {
        packet.extend(coord.to_be_bytes());
    }
    packet.extend([0, 0, 1]);
    packet
}

fn sample_actor(h: &mut Harness, play: &mut Session, terrain: &Terrain, packet: &[u8]) -> [u8; 4] {
    assert!(matches!(
        one(play, h, packet),
        Event::Object | Event::Terrain
    ));
    let progress = play
        .present(&mut h.scene, h.gpu.queue(), 32, terrain)
        .unwrap();
    assert_eq!(
        (
            progress.pending,
            progress.unmapped_cells,
            progress.unsupported_objects
        ),
        (0, 0, 0)
    );
    h.center()
}

fn wall(word: usize) -> Vec<u8> {
    let mut change = vec![0x23];
    change.extend(packed(POS));
    change.extend(sized(word));
    change
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_glass_blends_over_rear_actor_and_respects_front_actor_depth() {
    fn linear(byte: u8) -> f32 {
        let value = f32::from(byte) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    let base = tempfile::tempdir().unwrap();
    let folder = base.path().join("assets/minecraft/textures/blocks");
    std::fs::create_dir_all(&folder).unwrap();
    let file = std::fs::File::create(folder.join("glass.png")).unwrap();
    let mut png = png::Encoder::new(file, 1, 1);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header().unwrap();
    writer.write_image_data(&[5, 255, 34, 128]).unwrap();
    writer.finish().unwrap();
    let terrain = Terrain::load(Some(base.path()), &[]).unwrap();
    for srgb in [false, true] {
        let mut h = Harness::with_palette(srgb, *terrain.palette());
        h.camera.eye[1] = 4.85;
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        one(&mut play, &mut h, JOIN);
        one(&mut play, &mut h, &bulk());
        let mut sample = |packet: &[u8]| sample_actor(&mut h, &mut play, &terrain, packet);
        let empty = sample(&wall(0));
        let rear = sample(&spawn(None, 12));
        let through = sample(&wall(20 << 4));
        let hidden = sample(&[0x1c, ACTOR, 0, 0x20, 127]);
        assert_ne!(hidden, empty);
        assert_ne!(through, hidden);
        // Subtract the same glass over the empty scene. Its own lighting
        // cancels, leaving only the expected attenuation of the actor.
        for c in 0..3 {
            let expected = (linear(rear[c]) - linear(empty[c])) * (127. / 255.);
            let observed = linear(through[c]) - linear(hidden[c]);
            assert!(
                (observed - expected).abs() < 0.025,
                "sRGB={srgb} channel={c} {expected} vs {observed}"
            );
        }
        assert_eq!(sample(&[0x1c, ACTOR, 0, 0, 127]), through);
        let front = sample(&teleport(17));
        assert_ne!(front, through);
        assert_eq!(sample(&wall(0)), front);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_rebind_never_exposes_rear_actor_before_wall_upload() {
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut h = Harness::with_palette(true, *terrain.palette());
    h.camera.eye[1] = 4.85;
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    one(&mut play, &mut h, JOIN);
    let empty = h.center();
    let stone = sample_actor(&mut h, &mut play, &terrain, &bulk());
    assert_ne!(empty, stone);
    assert_eq!(
        sample_actor(&mut h, &mut play, &terrain, &spawn(None, 12)),
        stone
    );

    let replacement = Offscreen::rgba8(true).unwrap();
    h.scene
        .rebind(replacement.device(), replacement.queue(), capture::FORMAT);
    h.gpu = replacement;
    // Sixteen bytes can fit the moving instance but cannot restore the
    // wall. Do not expose a previously occluded actor while rebuilding.
    for _ in 0..3 {
        let (pixel, metrics) = h.frame(16);
        assert!(metrics.pending > 0);
        assert_eq!(pixel, empty);
    }
    assert_eq!(h.center(), stone);
    let visible = sample_actor(&mut h, &mut play, &terrain, &wall(0));
    assert_ne!(visible, stone);
    assert_ne!(visible, empty);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_protocol_actors_depth_visibility_removal_and_epoch() {
    for srgb in [true, false] {
        let mut h = Harness::new(srgb);
        h.camera.eye[1] = 4.85;
        let empty = h.center();
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        let epoch = h.scene.epoch();
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        assert_eq!(one(&mut play, &mut h, &bulk()), Event::Terrain);
        h.publish(&mut play);
        let red = h.center();
        assert!(red[0] > 100 && red[1] == 0 && red[2] == 0, "{red:?}");

        for kind in [None, Some(90), Some(91), Some(92)] {
            assert_eq!(one(&mut play, &mut h, &spawn(kind, 12)), Event::Object);
            h.publish(&mut play);
            let (behind, deferred) = h.frame(15);
            assert_eq!(behind, red);
            assert_eq!((deferred.pending, deferred.deferred_bytes), (1, 16));
            let (behind, uploaded) = h.frame(16);
            assert_eq!(behind, red, "actor at z=12 should be occluded: {kind:?}");
            assert_eq!(uploaded.uploaded, 16);

            assert_eq!(one(&mut play, &mut h, &teleport(17)), Event::Object);
            h.publish(&mut play);
            let (front, moved) = h.frame(16);
            assert_ne!(front, red, "actor at z=17 should cover the wall: {kind:?}");
            assert_ne!(
                front, empty,
                "actor should cover the center pixel: {kind:?}"
            );
            assert_eq!(moved.uploaded, 16);

            assert_eq!(
                one(&mut play, &mut h, &[0x1c, ACTOR, 0, 0x20, 127]),
                Event::Object
            );
            h.publish(&mut play);
            assert_eq!(h.center(), red, "invisible actor: {kind:?}");

            assert_eq!(
                one(&mut play, &mut h, &[0x1c, ACTOR, 0, 0, 127]),
                Event::Object
            );
            h.publish(&mut play);
            assert_eq!(h.center(), front, "revealed actor: {kind:?}");

            assert_eq!(one(&mut play, &mut h, &[0x13, 1, ACTOR]), Event::Object);
            h.publish(&mut play);
            assert_eq!(h.center(), red, "removed actor: {kind:?}");
        }

        assert_eq!(one(&mut play, &mut h, &spawn(Some(92), 17)), Event::Object);
        h.publish(&mut play);
        assert_ne!(h.center(), red);
        let _replacement = Session::new(&mut h.scene, Framing::default());
        assert!(!h.scene.is_current(&epoch));
        assert_eq!(
            play.close(&mut h.scene),
            Err(Error::Presentation(session::Error::WrongSession))
        );
        assert_eq!(h.center(), empty);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pilot_head_and_metadata_do_not_reuse_stale_state() {
    let mut h = Harness::new(true);
    h.camera.eye[1] = 5.60;
    let empty = h.center();
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    assert_eq!(one(&mut play, &mut h, &spawn(None, 17)), Event::Object);
    h.publish(&mut play);
    let (visor, metrics) = h.frame(16);
    assert_eq!(metrics.uploaded, 16);
    assert!(visor[0] > visor[1] && visor[1] > visor[2], "{visor:?}");

    assert_eq!(one(&mut play, &mut h, &[0x19, ACTOR, 128]), Event::Object);
    h.publish(&mut play);
    let (turned, metrics) = h.frame(16);
    assert_eq!(metrics.uploaded, 16);
    assert_ne!(turned, visor);
    assert_ne!(turned, empty);

    let other = ACTOR + 1;
    for packet in [&[0x19, other, 0][..], &[0x1c, other, 0, 0x20, 127]] {
        assert_eq!(
            one(&mut play, &mut h, packet),
            Event::Unsupported(packet[0])
        );
    }
    h.publish(&mut play);
    let (unchanged, metrics) = h.frame(16);
    assert_eq!(unchanged, turned);
    assert_eq!(metrics.uploaded, 0);

    assert_eq!(one(&mut play, &mut h, &[0x19, ACTOR, 0]), Event::Object);
    let crouch = [0x1c, ACTOR, 0, 0x02, 127];
    assert_eq!(one(&mut play, &mut h, &crouch), Event::Object);
    h.publish(&mut play);
    let (crouched, metrics) = h.frame(16);
    assert_eq!(metrics.uploaded, 16);
    assert_eq!(crouched, empty);

    assert_eq!(one(&mut play, &mut h, &crouch), Event::Object);
    h.publish(&mut play);
    assert_eq!(h.frame(16).1.uploaded, 0);

    let stand = [0x1c, ACTOR, 0, 0, 127];
    assert_eq!(one(&mut play, &mut h, &stand), Event::Object);
    h.publish(&mut play);
    assert_eq!(h.center(), visor);

    assert_eq!(
        one(&mut play, &mut h, &[0x1c, ACTOR, 0, 0x20, 127]),
        Event::Object
    );
    h.publish(&mut play);
    assert_eq!(h.frame(0).0, empty, "hide clears the previous instance");

    assert_eq!(one(&mut play, &mut h, &teleport(18)), Event::Object);
    assert_eq!(
        one(&mut play, &mut h, &[0x1c, ACTOR, 1, 0, 127]),
        Event::Object
    );
    h.publish(&mut play);
    let (hidden, metrics) = h.frame(16);
    assert_eq!(hidden, empty);
    assert_eq!(metrics.uploaded, 0);

    assert_eq!(one(&mut play, &mut h, &stand), Event::Object);
    h.publish(&mut play);
    let (visible, metrics) = h.frame(16);
    assert_eq!(visible, visor);
    assert_eq!(metrics.uploaded, 16);
}
