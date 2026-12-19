use super::item_tests::{START, STOP, sword};
use super::*;

// Freeze the movement clock and check the entire stream through the next
// idle read, including the number of completed frames.
pub(super) fn expect_frames(
    pump: &mut Pump<&mut SwingPeer>,
    scene: &mut Scene,
    now: Instant,
    frames: &[&[u8]],
) {
    for _ in 0..32 {
        match pump.poll(scene, now).unwrap() {
            Step::Pending => {
                let peer = &mut pump.live.as_mut().unwrap().stream;
                assert_eq!(std::mem::take(&mut peer.sent), frames.concat());
                assert_eq!(std::mem::take(&mut peer.flushes), frames.len());
                return;
            }
            Step::Progress => {}
            step => panic!("unexpected step while draining writes: {step:?}"),
        }
    }
    panic!("item use never became idle");
}

fn press_again(pump: &mut Pump<&mut SwingPeer>, scene: &mut Scene, now: Instant) {
    // The server interruption already stopped use. Releasing the old press
    // must not emit a second stop, and only a fresh press can restart it.
    pump.secondary(scene, false, now).unwrap();
    expect_frames(pump, scene, now, &[]);
    pump.secondary(scene, true, now).unwrap();
    expect_frames(pump, scene, now, &[START]);
}

const SWORD: &[u8] = &[10, 0x2f, 0, 0, 36, 1, 11, 1, 0, 9, 0];

fn receive(
    pump: &mut Pump<&mut SwingPeer>,
    scene: &mut Scene,
    now: Instant,
    bytes: &[u8],
    event: Event,
) {
    pump.live
        .as_mut()
        .unwrap()
        .stream
        .incoming
        .get_mut()
        .extend_from_slice(bytes);
    assert_eq!(pump.poll(scene, now), Ok(Step::Event(event)));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_survives_neighbor_update_but_stops_on_identical_selected_stack() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = sword(&mut scene, &mut peer, now);
    pump.secondary(&scene, true, now).unwrap();
    expect_frames(&mut pump, &mut scene, now, &[START]);

    let mut neighbor = SWORD.to_vec();
    neighbor[4] = 37;
    receive(&mut pump, &mut scene, now, &neighbor, Event::Inventory);
    expect_frames(&mut pump, &mut scene, now, &[]);
    let hotbar = pump.session(&scene).unwrap().hotbar();
    assert_eq!(hotbar[0], hotbar[1]);
    // An authoritative replacement of slot 36 ends the hold even when
    // every stack byte matches. The adjacent slot must not have ended it.
    receive(&mut pump, &mut scene, now, SWORD, Event::Inventory);
    assert_eq!(pump.session(&scene).unwrap().hotbar(), hotbar);
    expect_frames(&mut pump, &mut scene, now, &[STOP]);
    press_again(&mut pump, &mut scene, now);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_does_not_leak_across_death_or_direct_respawn() {
    const DEAD: &[u8] = &[10, 6, 0, 0, 0, 0, 17, 0, 0, 0, 0];
    const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let bytes = positioned().incoming.into_inner();
    let correction = &bytes[bytes.len() - 35..];
    let mut ack = correction.to_vec();
    ack[1] = 6;
    for death in [true, false] {
        let mut peer = SwingPeer::default();
        let mut pump = sword(&mut scene, &mut peer, now);
        pump.secondary(&scene, true, now).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[START]);
        if death {
            receive(&mut pump, &mut scene, now, DEAD, Event::Vitals);
            assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
            expect_frames(&mut pump, &mut scene, now, &[]);
            pump.input(&scene, Input::RequestRespawn).unwrap();
            expect_frames(&mut pump, &mut scene, now, &[&[2, 0x16, 0]]);
        }
        receive(&mut pump, &mut scene, now, RESPAWN, Event::Respawn);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);
        expect_frames(&mut pump, &mut scene, now, &[]);
        // Restore the identical pose, slot and item. Neither a delayed
        // release nor a new start belongs to this life until fresh input.
        receive(&mut pump, &mut scene, now, correction, Event::Correction);
        expect_frames(&mut pump, &mut scene, now, &[&ack]);
        receive(&mut pump, &mut scene, now, &[2, 9, 0], Event::HeldItem);
        receive(&mut pump, &mut scene, now, SWORD, Event::Inventory);
        pump.input(&scene, Input::Focus(true)).unwrap();
        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
        expect_frames(&mut pump, &mut scene, now, &[]);
        press_again(&mut pump, &mut scene, now);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_releases_before_switching_slots_and_never_resumes_on_return() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for change in [Input::SelectSlot(1), Input::ScrollSlot(1)] {
        let mut peer = SwingPeer::default();
        let mut pump = sword(&mut scene, &mut peer, now);
        pump.secondary(&scene, true, now).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[START]);
        pump.input(&scene, change).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[STOP, &[3, 9, 0, 1]]);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(1));
        pump.input(&scene, Input::SelectSlot(0)).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[&[3, 9, 0, 0]]);
        press_again(&mut pump, &mut scene, now);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_stops_after_first_correction_ack_even_with_more_buffered() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = sword(&mut scene, &mut peer, now);
    pump.secondary(&scene, true, now).unwrap();
    expect_frames(&mut pump, &mut scene, now, &[START]);

    let bytes = positioned().incoming.into_inner();
    let correction = &bytes[bytes.len() - 35..];
    let mut ack = correction.to_vec();
    ack[1] = 6;
    pump.live
        .as_mut()
        .unwrap()
        .stream
        .incoming
        .get_mut()
        .extend(correction.repeat(2));
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Correction))
    );
    // Replies are mandatory. A stream of corrections must still leave a
    // chance for the release immediately after the first acknowledgement.
    for _ in 0..4 {
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    }
    let stream = &mut pump.live.as_mut().unwrap().stream;
    assert_eq!(
        std::mem::take(&mut stream.sent),
        [ack.as_slice(), STOP].concat()
    );
    assert_eq!(std::mem::take(&mut stream.flushes), 2);
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Correction))
    );
    expect_frames(&mut pump, &mut scene, now, &[&ack]);
    press_again(&mut pump, &mut scene, now);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_buffered_seventeenth_event_cancels_a_start_before_any_write() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut time = [0; 18];
    time[..2].copy_from_slice(&[17, 3]);
    for (packet, event) in [
        (&[2, 9, 1][..], Event::HeldItem),
        (&[6, 0x2f, 0, 0, 36, 255, 255][..], Event::Inventory),
    ] {
        let mut peer = SwingPeer::default();
        let mut pump = sword(&mut scene, &mut peer, now);
        pump.secondary(&scene, true, now).unwrap();
        let incoming = pump.live.as_mut().unwrap().stream.incoming.get_mut();
        incoming.extend(time.repeat(16));
        incoming.extend_from_slice(packet);
        for _ in 0..16 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(Event::Time)));
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(event)));
        expect_frames(&mut pump, &mut scene, now, &[]);
        pump.secondary(&scene, false, now).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[]);
    }
}
