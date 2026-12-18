//! Local player control must follow actual ride and sleep transitions only.
use super::*;
use kestrel_client::play::Readiness;
use kestrel_protocol::Error::{FrameSize, Packet};

fn attach(passenger: i32, vehicle: i32, leash: bool) -> Vec<u8> {
    let mut body = vec![0x1b];
    body.extend(passenger.to_be_bytes());
    body.extend(vehicle.to_be_bytes());
    body.push(u8::from(leash));
    body
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_unrelated_attachments_and_animations_leave_walking_ready() {
    const LOCAL: u8 = 0x42; // JOIN's entity ID
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    assert_eq!(one(&mut play, &mut h, &bulk()), Event::Terrain);
    // Stand on the stone block at POS and drain the correction acknowledgement.
    let position = correction([-8.5, 5., 15.5], 35., 0);
    assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
    assert!(play.take_reply(&h.scene).unwrap().is_some());
    assert_eq!(play.readiness(), Readiness::Ready);
    let pose = play.pose().unwrap();
    let camera = play.camera(1.62, 1., 128.).unwrap();
    let local = i32::from(LOCAL);
    let mut remote_bed = vec![0x0a, 0xac, 2]; // Player 300
    remote_bed.extend(packed(POS));

    for body in [
        attach(300, local, false),
        attach(local, 300, true),
        attach(local, -1, true),
        remote_bed,
        vec![0x0b, 0xac, 2, 2], // Remote wake
        vec![0x0b, LOCAL, 0],
        vec![0x0b, LOCAL, 1],
        vec![0x0b, LOCAL, 3],
        vec![0x0b, LOCAL, 4],
        vec![0x0b, LOCAL, 5],
        vec![0x0b, LOCAL, 255],
        attach(local, -1, false), // Already dismounted
        vec![0x0b, LOCAL, 2],     // Already awake
    ] {
        assert_eq!(
            one(&mut play, &mut h, &body),
            Event::Unsupported(body[0]),
            "{body:?}"
        );
        assert_eq!(play.readiness(), Readiness::Ready, "{body:?}");
        assert_eq!(play.pose(), Some(pose), "{body:?}");
        assert_eq!(play.camera_target(), Some(local), "{body:?}");
        let view = play.camera(1.62, 1., 128.).unwrap();
        assert_eq!(
            (view.eye, view.yaw, view.pitch),
            (camera.eye, camera.yaw, camera.pitch),
            "{body:?}"
        );
        assert_eq!(play.take_reply(&h.scene), Ok(None), "{body:?}");
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_only_destroying_the_current_vehicle_requires_a_fresh_correction() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    let position = correction([-8.5, 5., 15.5], 0., 0); // Above POS in bulk().
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    assert_eq!(one(&mut play, &mut h, &bulk()), Event::Terrain);
    assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
    assert_eq!(play.readiness(), Readiness::Ready);

    assert_eq!(
        one(&mut play, &mut h, &attach(66, 44, false)),
        Event::Riding
    );
    assert_eq!(play.vehicle(), Some(44));
    assert_eq!(play.readiness(), Readiness::Unsupported);
    assert_eq!(one(&mut play, &mut h, &[0x13, 1, 7]), Event::Object);
    assert_eq!(play.vehicle(), Some(44));
    assert_eq!(play.readiness(), Readiness::Unsupported);

    // The replacement shares the old vehicle's low byte.
    assert_eq!(
        one(&mut play, &mut h, &attach(66, 300, false)),
        Event::Riding
    );
    assert_eq!(play.vehicle(), Some(300));
    assert_eq!(one(&mut play, &mut h, &[0x13, 1, 44]), Event::Object);
    assert_eq!(play.vehicle(), Some(300));
    assert_eq!(play.readiness(), Readiness::Unsupported);

    let sheep = animal(8, 91, 17);
    let block = object(18); // ID 9
    assert_eq!(one(&mut play, &mut h, &sheep), Event::Object);
    assert_eq!(one(&mut play, &mut h, &block), Event::Object);

    // Destroy Entities uses VarInts. Remove the active vehicle between two other IDs.
    let destroy = [0x13, 3, 8, 0xac, 0x02, 9];
    assert_eq!(one(&mut play, &mut h, &destroy), Event::Riding);
    assert_eq!(play.vehicle(), None);
    assert_eq!(play.readiness(), Readiness::WaitingCorrection);

    // Reusing both IDs would fail if removal stopped at the vehicle.
    assert_eq!(one(&mut play, &mut h, &sheep), Event::Object);
    assert_eq!(one(&mut play, &mut h, &block), Event::Object);
    assert_eq!(play.readiness(), Readiness::WaitingCorrection);
    assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
    assert_eq!(play.readiness(), Readiness::Ready);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_walking_needs_a_correction_after_both_wake_and_dismount() {
    let mut h = Harness::new(true);
    let mount = b"\x1b\0\0\0\x42\0\0\x01\x2c\0";
    let bed = [&[0x0a, 0x42][..], &packed(POS)].concat();
    let dismount = (&b"\x1b\0\0\0\x42\xff\xff\xff\xff\0"[..], Event::Riding);
    let wake = (&[0x0b, 0x42, 2][..], Event::Sleeping);
    let position = correction([-8.5, 5., 15.5], 0., 0);
    let state = |s: &Session| (s.vehicle(), s.sleeping());

    for ((first, first_event), remaining, (last, last_event)) in [
        (dismount, (None, true), wake),
        (wake, (Some(300), false), dismount),
    ] {
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        assert_eq!(one(&mut play, &mut h, &bulk()), Event::Terrain);
        assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
        assert_eq!(play.readiness(), Readiness::Ready);

        assert_eq!(one(&mut play, &mut h, mount), Event::Riding);
        assert_eq!(play.readiness(), Readiness::Unsupported);
        assert_eq!(one(&mut play, &mut h, &bed), Event::Sleeping);
        assert_eq!(state(&play), (Some(300), true));
        assert_eq!(play.readiness(), Readiness::Unsupported);

        assert_eq!(one(&mut play, &mut h, first), first_event);
        assert_eq!(state(&play), remaining);
        assert_eq!(play.readiness(), Readiness::Unsupported);
        // Even a known walkable position cannot clear the remaining restriction.
        assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
        assert_eq!(state(&play), remaining);
        assert_eq!(play.readiness(), Readiness::Unsupported);

        assert_eq!(one(&mut play, &mut h, last), last_event);
        assert_eq!(state(&play), (None, false));
        assert_eq!(play.readiness(), Readiness::WaitingCorrection);
        assert_eq!(one(&mut play, &mut h, &position), Event::Correction);
        assert_eq!(play.readiness(), Readiness::Ready);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_dismount_and_wake_invalidate_relative_position_but_preserve_rotation() {
    let mut h = Harness::new(true);
    let mount = b"\x1b\0\0\0\x42\0\0\0\x07\0";
    let detach = b"\x1b\0\0\0\x42\xff\xff\xff\xff\0";
    let bed = [&[0x0a, 0x42][..], &packed(POS)].concat();
    let wake = [0x0b, 0x42, 2];
    for (enter, leave, event) in [
        (mount.as_slice(), detach.as_slice(), Event::Riding),
        (bed.as_slice(), wake.as_slice(), Event::Sleeping),
    ] {
        for flags in [1, 2, 4, 7, 0x1f, 0x18] {
            let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
            assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
            assert_eq!(one(&mut play, &mut h, enter), event);
            // Even an acknowledged position while riding or asleep expires on exit.
            let mut base = correction([1., 64., 1.], 45., 0);
            base[29..33].copy_from_slice(&12f32.to_be_bytes());
            assert_eq!(one(&mut play, &mut h, &base), Event::Correction);
            assert!(play.take_reply(&h.scene).unwrap().is_some());
            assert_eq!(one(&mut play, &mut h, leave), event);
            assert_eq!(play.readiness(), Readiness::WaitingCorrection);

            let feet = [2., 65., -1.];
            let next = zipped(&correction(feet, -15., flags));
            let result = play.receive(&mut h.scene, &mut next.as_slice());
            if flags == 0x18 {
                assert_eq!(result, Ok(Event::Correction));
                let pose = play.pose().unwrap();
                assert_eq!((pose.feet, pose.yaw, pose.pitch), (feet, 30., 12.));
                assert_eq!(play.readiness(), Readiness::WaitingTerrain);
                assert!(play.take_reply(&h.scene).unwrap().is_some());
            } else {
                assert_eq!(result, Err(Error::Phase), "{event:?} flags {flags:#x}");
                assert_eq!(play.pose(), None);
                assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
            }
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_riding_and_sleeping_clear_on_same_dimension_respawn_and_reconnect() {
    let mut h = Harness::new(true);
    let attach = b"\x1b\0\0\0\x42\0\0\x01\x2c\0";
    let bed = [&[0x0a, 0x42][..], &packed(POS)].concat();
    let respawn = b"\x07\0\0\0\0\x01\0\x04flat";
    let state = |s: &Session| (s.vehicle(), s.sleeping());
    for (packet, event, active) in [
        (attach.as_slice(), Event::Riding, (Some(300), false)),
        (bed.as_slice(), Event::Sleeping, (None, true)),
    ] {
        let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        let epoch = h.scene.epoch();
        assert_eq!(one(&mut play, &mut h, packet), event);
        assert_eq!(state(&play), active);

        // A new life in the same dimension retains the world.
        assert_eq!(one(&mut play, &mut h, respawn), Event::Respawn);
        assert!(h.scene.is_current(&epoch));
        assert_eq!(state(&play), (None, false));

        // Reapply the restriction so close must clear it independently.
        assert_eq!(one(&mut play, &mut h, packet), event);
        assert_eq!(state(&play), active);
        play.close(&mut h.scene).unwrap();
        assert_eq!(state(&play), (None, false));

        let mut next = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
        assert_eq!(state(&next), (None, false));
        assert!(matches!(one(&mut next, &mut h, JOIN), Event::Join(_)));
        assert_eq!(state(&next), (None, false));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_malformed_bed_animation_or_attachment_retires_joined_session() {
    let mut h = Harness::new(true);
    let framing = Framing::negotiated(&[0]).unwrap();
    let suffix = zipped(&[0, 8]);
    for (body, error) in [
        (&[0x0a, 66, 0, 0, 0, 0, 0, 0, 0][..], FrameSize), // Short bed position.
        (&[0x0b, 66, 2, 0], FrameSize),                    // Extra byte after wake.
        (&[0x1b, 0, 0, 0, 66, 0, 0, 0, 9, 2], Packet),     // Invalid leash flag.
    ] {
        let mut play = Session::new(&mut h.scene, framing);
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        let epoch = h.scene.epoch();
        assert_eq!(one(&mut play, &mut h, &[0, 7]), Event::KeepAlive(7));

        let bytes = [zipped(body), suffix.clone()].concat();
        let mut input = bytes.as_slice();
        assert_eq!(
            play.receive(&mut h.scene, &mut input),
            Err(Error::Wire(error)),
            "packet {:#04x}",
            body[0]
        );
        assert!(!h.scene.is_current(&epoch));
        assert_eq!(play.dimension(), None);
        assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
        assert_eq!(play.receive(&mut h.scene, &mut input), Err(Error::Closed));
        assert_eq!(input, suffix);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_local_player_cannot_be_their_own_vehicle() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    let bytes = zipped(&attach(66, 66, false));
    assert_eq!(
        play.receive(&mut h.scene, &mut bytes.as_slice()),
        Err(Error::Phase)
    );
    assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
}
