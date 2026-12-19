use super::item_tests::sword;
use super::*;

// Leave the next action queued until the next turn. Draining everything
// at one timestamp would miss starvation when every turn is a tick apart.
fn one_frame(pump: &mut Pump<&mut SwingPeer>, scene: &mut Scene, now: Instant) -> Vec<u8> {
    for _ in 0..8 {
        assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
        let peer = &mut pump.live.as_mut().unwrap().stream;
        if peer.flushes != 0 {
            assert_eq!(std::mem::take(&mut peer.flushes), 1);
            return std::mem::take(&mut peer.sent);
        }
    }
    panic!("no frame flushed");
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_and_due_walking_alternate_under_repeated_snowball_taps() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = sword(&mut scene, &mut peer, now);
    let incoming = pump.live.as_mut().unwrap().stream.incoming.get_mut();
    incoming.extend([
        10, 0x23, 0, 0, 0, 0, 0, 0, 0, 1, 16, // Extend support to (0, 0, 1).
        10, 0x2f, 0, 0, 36, 1, 76, 8, 0, 0, 0, // Eight snowballs in the selected slot.
    ]);
    for event in [Event::Terrain, Event::Inventory] {
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(event)));
    }
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    let throw = [&[19, 8][..], &[255; 9], &[1, 76, 8, 0, 0, 0], &[0; 3]].concat();
    let mut z = 0.5_f64;
    for tap in 0..4 {
        for held in [true, false] {
            pump.secondary(&scene, held, now).unwrap();
        }
        if tap != 0 {
            // The last flush was a throw and W is due. Walk first.
            now += SAMPLE;
            z += 0.10;
            let mut movement = vec![26, 4];
            for value in [0.5, 1., z] {
                movement.extend(value.to_be_bytes());
            }
            movement.push(1);
            assert_eq!(one_frame(&mut pump, &mut scene, now), movement);
            // W is due again, but the waiting tap now gets its turn.
            now += SAMPLE;
        }
        assert_eq!(one_frame(&mut pump, &mut scene, now), throw);
    }
}
