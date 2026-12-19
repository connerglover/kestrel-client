use super::*;
use super::item_tests::{START, STOP, sword};

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_turn_after_first_byte_must_not_release_the_hold() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for cut in [1, START.len()] {
        let mut peer = SwingPeer::default();
        let mut pump = sword(&mut scene, &mut peer, now);
        pump.secondary(&scene, true, now).unwrap();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        pump.live.as_mut().unwrap().stream.next_write = Some(cut);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        pump.input(&scene, Input::Look(5., 0.)).unwrap();
        assert_eq!(drain(&mut pump, &mut scene, now), START);
        pump.secondary(&scene, false, now).unwrap();
        assert_eq!(drain(&mut pump, &mut scene, now), STOP);
    }
}

fn drain(pump: &mut Pump<&mut SwingPeer>, scene: &mut Scene, now: Instant) -> Vec<u8> {
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Event(_) | Step::Progress => (),
            Step::Pending => return std::mem::take(&mut pump.live.as_mut().unwrap().stream.sent),
            Step::Eof => panic!("unexpected end of fixture"),
        }
    }
    panic!("item use failed to settle");
}

fn check_position(pump: &mut Pump<&mut SwingPeer>, scene: &mut Scene, now: Instant, z: f64) {
    let bytes = drain(pump, scene, now);
    let [x, y, sent_z] = pump.session(scene).unwrap().pose().unwrap().feet;
    assert_eq!([x, y], [0.5, 1.]);
    assert!((sent_z - z).abs() < 1e-12, "got z={sent_z}, expected {z}");
    let mut position = vec![26, 0x04];
    for coordinate in [x, y, sent_z] {
        position.extend(coordinate.to_be_bytes());
    }
    position.push(1);
    assert_eq!(bytes, position);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_slows_walking_only_while_a_sword_is_held_in_use() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    const SWORD: u16 = 267;
    const SNOWBALL: u16 = 332;
    for (item, sneak, advance, retreat) in [
        (SWORD, false, 0.02, 0.10),
        (SWORD, true, 0.006, 0.03),
        (SNOWBALL, false, 0.10, 0.10),
    ] {
        let mut peer = SwingPeer {
            incoming: positioned().incoming,
            ..Default::default()
        };
        let [hi, lo] = item.to_be_bytes();
        let stack = [hi, lo, 1, 0, 0, 0];
        let incoming = peer.incoming.get_mut();
        incoming.extend([10, 0x2f, 0, 0, 36]);
        incoming.extend(stack);
        incoming.extend([2, 0x09, 0]);
        let mut pump = Pump::start(&mut scene, &mut peer, Default::default(), now);
        drain(&mut pump, &mut scene, now);
        pump.input(&scene, Input::Focus(true)).unwrap();
        if sneak {
            pump.input(&scene, Input::Sneak(true)).unwrap();
            drain(&mut pump, &mut scene, now);
            assert!(pump.sneaking(&scene).unwrap());
        }
        pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
        pump.secondary(&scene, true, now).unwrap();
        let press = [&[19, 0x08][..], &[255; 9], &stack, &[0; 3]].concat();
        assert_eq!(drain(&mut pump, &mut scene, now), press);
        let held = now + SAMPLE;
        check_position(&mut pump, &mut scene, held, 0.5 + advance);

        // Reverse to stay on the fixture's single support block. Releasing
        // a sword must preserve sneak, while instant use has no release.
        pump.secondary(&scene, false, held).unwrap();
        let release = drain(&mut pump, &mut scene, held);
        if item == SWORD {
            assert_eq!(release, [11, 7, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        } else {
            assert!(release.is_empty());
        }
        pump.input(&scene, Input::Key(Key::Forward, false)).unwrap();
        pump.input(&scene, Input::Key(Key::Backward, true)).unwrap();
        check_position(
            &mut pump,
            &mut scene,
            held + SAMPLE,
            0.5 + advance - retreat,
        );
    }
}
