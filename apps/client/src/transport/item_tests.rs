use super::item_order::expect_frames;
use super::*;

pub(super) const START: &[u8] = &[
    19, 0x08, 255, 255, 255, 255, 255, 255, 255, 255, 255, // Air sentinel and face.
    1, 11, 1, 0, 9, 0, // Iron sword with damage 9, no tag.
    0, 0, 0,
];
pub(super) const STOP: &[u8] = &[11, 0x07, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0];

pub(super) fn sword<'a>(
    scene: &mut Scene,
    peer: &'a mut SwingPeer,
    now: Instant,
) -> Pump<&'a mut SwingPeer> {
    peer.incoming = positioned().incoming;
    peer.incoming.get_mut().extend([
        2, 0x09, 0, // Server selects the first hotbar slot.
        10, 0x2f, 0, 0, 36, 1, 11, 1, 0, 9, 0,
    ]);
    let mut pump = Pump::start(scene, peer, Default::default(), now);
    assert!(matches!(
        pump.poll(scene, now),
        Ok(Step::Event(Event::Join(_)))
    ));
    for expected in [
        Step::Progress,
        Step::Progress,
        Step::Event(Event::Terrain),
        Step::Event(Event::Correction),
        Step::Progress,
        Step::Progress,
        Step::Event(Event::HeldItem),
        Step::Event(Event::Inventory),
        Step::Pending,
    ] {
        assert_eq!(pump.poll(scene, now), Ok(expected));
    }
    let peer = &mut pump.live.as_mut().unwrap().stream;
    assert_eq!(peer.flushes, 2);
    peer.sent.clear();
    peer.flushes = 0;
    pump.input(scene, Input::Focus(true)).unwrap();
    let session = pump.session(scene).unwrap();
    assert_eq!(session.readiness(), Readiness::Ready);
    assert_eq!(session.selected_slot(), Some(0));
    assert_eq!(session.hotbar()[0].unwrap().id, 267);
    pump
}

// Return immediately after the requested physical edge, before sampling it.
fn edge<'a>(
    scene: &mut Scene,
    peer: &'a mut SwingPeer,
    now: Instant,
    held: bool,
) -> Pump<&'a mut SwingPeer> {
    let mut pump = sword(scene, peer, now);
    pump.secondary(scene, true, now).unwrap();
    if !held {
        for _ in 0..3 {
            assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
        }
        let stream = &mut pump.live.as_mut().unwrap().stream;
        assert_eq!(stream.sent, START);
        assert_eq!(stream.flushes, 1);
        stream.sent.clear();
        stream.flushes = 0;
        pump.secondary(scene, false, now).unwrap();
    }
    pump
}

fn stall(pump: &mut Pump<&mut SwingPeer>, scene: &mut Scene, now: Instant) {
    pump.live.as_mut().unwrap().stream.next_write = Some(0);
    assert_eq!(pump.poll(scene, now), Ok(Step::Pending));
    assert!(pump.live.as_ref().unwrap().stream.next_write.is_none());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_repress_waits_for_one_previous_release_at_every_write_boundary() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    // No sample yet, a zero-byte stall, any accepted prefix, or a stalled flush.
    for split in std::iter::once(None).chain((0..=STOP.len()).map(Some)) {
        let mut peer = SwingPeer::default();
        let mut pump = edge(&mut scene, &mut peer, now, false);
        if let Some(n) = split {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            if n > 0 {
                pump.live.as_mut().unwrap().stream.next_write = Some(n);
                assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            }
            if n == STOP.len() {
                let stream = &mut pump.live.as_mut().unwrap().stream;
                stream.next_flush_error = Some(ErrorKind::WouldBlock);
                assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
            } else {
                stall(&mut pump, &mut scene, now);
            }
            let stream = &pump.live.as_ref().unwrap().stream;
            assert_eq!(stream.sent, STOP[..n]);
            assert_eq!(stream.flushes, 0);
        }
        pump.secondary(&scene, true, now).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[STOP, START]);
        pump.secondary(&scene, false, now).unwrap();
        expect_frames(&mut pump, &mut scene, now, &[STOP]);
        expect_frames(&mut pump, &mut scene, now, &[]);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_repress_survives_the_previous_start_still_flushing() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let mut peer = SwingPeer::default();
    let mut pump = edge(&mut scene, &mut peer, now, true);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    let stream = &mut pump.live.as_mut().unwrap().stream;
    stream.next_flush_error = Some(ErrorKind::Interrupted);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    assert_eq!(pump.live.as_ref().unwrap().stream.flushes, 0);
    pump.secondary(&scene, false, now).unwrap();
    pump.secondary(&scene, true, now).unwrap();
    expect_frames(&mut pump, &mut scene, now, &[START, STOP, START]);
    pump.secondary(&scene, false, now).unwrap();
    expect_frames(&mut pump, &mut scene, now, &[STOP]);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_stalled_release_survives_repress_cancellation_without_later_replay() {
    enum Cancel {
        Blur,
        Release,
        Expire,
        Replace,
    }
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for cancel in [
        Cancel::Blur,
        Cancel::Release,
        Cancel::Expire,
        Cancel::Replace,
    ] {
        let mut peer = SwingPeer::default();
        let mut pump = edge(&mut scene, &mut peer, now, false);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        stall(&mut pump, &mut scene, now);
        pump.secondary(&scene, true, now).unwrap();
        let mut resume = now;
        match cancel {
            Cancel::Blur => {
                pump.input(&scene, Input::Focus(false)).unwrap();
                pump.input(&scene, Input::Focus(true)).unwrap();
            }
            Cancel::Release => pump.secondary(&scene, false, now).unwrap(),
            Cancel::Expire => resume += Duration::from_millis(250),
            Cancel::Replace => {
                // A new server revision cancels the queued press even when
                // every byte of the selected sword is unchanged.
                let stream = &mut pump.live.as_mut().unwrap().stream;
                stream
                    .incoming
                    .get_mut()
                    .extend([10, 0x2f, 0, 0, 36, 1, 11, 1, 0, 9, 0]);
                assert_eq!(
                    pump.poll(&mut scene, now),
                    Ok(Step::Event(Event::Inventory))
                );
            }
        }
        if resume == now {
            expect_frames(&mut pump, &mut scene, resume, &[STOP]);
        } else {
            // Expiry still allows the overdue movement sample after the release.
            expect_frames(&mut pump, &mut scene, resume, &[STOP, &[2, 3, 1]]);
        }
        pump.secondary(&scene, false, resume).unwrap();
        expect_frames(&mut pump, &mut scene, resume, &[]);
        pump.secondary(&scene, true, resume).unwrap();
        expect_frames(&mut pump, &mut scene, resume, &[START]);
        pump.secondary(&scene, false, resume).unwrap();
        expect_frames(&mut pump, &mut scene, resume, &[STOP]);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_start_expires_at_250ms_before_first_byte_even_after_stall() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let expiry = now + Duration::from_millis(250);
    let before = expiry - Duration::from_millis(1);
    let mut peer = SwingPeer::default();
    let mut pump = edge(&mut scene, &mut peer, now, true);
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
    assert_eq!(peer.sent, START);
    assert_eq!(peer.flushes, 1);

    // Expire while queued, sampled or after a WouldBlock near the boundary.
    for polls in 0..=2 {
        let mut peer = SwingPeer::default();
        let mut pump = edge(&mut scene, &mut peer, now, true);
        if polls > 0 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        }
        if polls == 2 {
            stall(&mut pump, &mut scene, before);
        }
        for _ in 0..3 {
            assert_eq!(pump.poll(&mut scene, expiry), Ok(Step::Progress));
        }
        assert_eq!(pump.poll(&mut scene, expiry), Ok(Step::Pending));
        pump.secondary(&scene, false, expiry).unwrap();
        assert_eq!(pump.poll(&mut scene, expiry), Ok(Step::Pending));
        assert_eq!(peer.sent, [2, 3, 1]); // Only the overdue movement sample.
        assert_eq!(peer.flushes, 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_stalled_start_and_release_reframe_after_split_compression_change() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for (held, plain) in [(true, START), (false, STOP)] {
        let mut peer = SwingPeer::default();
        let mut pump = edge(&mut scene, &mut peer, now, held);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        stall(&mut pump, &mut scene, now);
        let stream = &mut pump.live.as_mut().unwrap().stream;
        stream.incoming.get_mut().extend([2, 0x46]);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        let stream = &mut pump.live.as_mut().unwrap().stream;
        assert!(stream.sent.is_empty());
        stream.incoming.get_mut().push(64);
        assert_eq!(
            pump.poll(&mut scene, now),
            Ok(Step::Event(Event::Compression))
        );
        for _ in 0..3 {
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        let mut reframed = vec![plain[0] + 1, 0];
        reframed.extend_from_slice(&plain[1..]);
        assert_eq!(peer.sent, reframed);
        assert_eq!(peer.flushes, 1);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_secondary_start_and_release_write_or_flush_timeout_at_five_seconds() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let deadline = now + Duration::from_secs(5);
    let before = deadline - Duration::from_millis(1);
    for (held, frame) in [(true, START), (false, STOP)] {
        // A release remains mandatory even with no bytes accepted. A start
        // acquires that obligation only after the first byte is accepted.
        for split in [0, 1, frame.len()] {
            if held && split == 0 {
                continue;
            }
            let mut peer = SwingPeer::default();
            let mut pump = edge(&mut scene, &mut peer, now, held);
            let epoch = scene.epoch();
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            if split == 0 {
                stall(&mut pump, &mut scene, now);
                // A fresh sample may not extend the original deadline.
                assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
            } else {
                pump.live.as_mut().unwrap().stream.next_write = Some(split);
                assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            }
            if split == frame.len() {
                let stream = &mut pump.live.as_mut().unwrap().stream;
                stream.next_flush_error = Some(ErrorKind::WouldBlock);
                assert_eq!(pump.poll(&mut scene, before), Ok(Step::Pending));
            } else {
                stall(&mut pump, &mut scene, before);
            }
            assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
            assert!(!scene.is_current(&epoch));
            assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
            assert_eq!(peer.sent, frame[..split]);
            assert!(peer.next_flush_error.is_none());
            assert_eq!(peer.flushes, 0);
        }
    }
}
