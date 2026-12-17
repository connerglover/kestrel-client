use super::*;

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
