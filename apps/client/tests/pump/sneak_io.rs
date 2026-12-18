//! Sneak transitions on the scripted stream for Join's local entity 66.
use super::*;

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_stalled_start_observes_new_compression_and_original_write_deadline() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for expire in [false, true] {
        let (mut pump, stream) = pending_start(&mut scene, now);
        stream
            .0
            .borrow_mut()
            .writes
            .push_back(Err(ErrorKind::WouldBlock.into()));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        let later = now + Duration::from_secs(4);
        // Split just before the new threshold, then retry under that framing.
        stream.0.borrow_mut().reads.push_back(Ok(&[2, 0x46]));
        assert_eq!(pump.poll(&mut scene, later), Ok(Step::Progress));
        expect_idle(&mut pump, &mut scene, &stream, later, Step::Pending);
        stream.0.borrow_mut().reads.push_back(Ok(&[64]));
        assert_eq!(next(&mut pump, &mut scene, later), Event::Compression);
        expect_idle(&mut pump, &mut scene, &stream, later, Step::Progress);
        if expire {
            assert_eq!(
                pump.poll(&mut scene, now + Duration::from_secs(5)),
                Err(Error::Timeout)
            );
            assert!(stream.0.borrow().sent.is_empty());
        } else {
            expect_flush(
                &mut pump,
                &mut scene,
                &stream,
                later,
                &[5, 0, 0x0b, 66, 0, 0],
            );
            assert_eq!(pump.sneaking(&scene), Ok(true));
        }
    }
}

const START: &[u8] = &[4, 0x0b, 66, 0, 0];
const STOP: &[u8] = &[4, 0x0b, 66, 1, 0];

fn pending_start(scene: &mut Scene, now: Instant) -> (Pump<Stream>, Stream) {
    let (mut pump, stream) = on_floor(scene, now);
    pump.input(scene, Input::Focus(true)).unwrap();
    pump.input(scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, scene, &stream, now, Step::Progress);
    assert_eq!(pump.sneaking(scene), Ok(false));
    (pump, stream)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_release_or_focus_loss_withdraws_a_start_before_its_first_byte() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for cancel in [Input::Sneak(false), Input::Focus(false)] {
        let (mut pump, stream) = pending_start(&mut scene, now);
        stream
            .0
            .borrow_mut()
            .writes
            .push_back(Err(ErrorKind::WouldBlock.into()));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        assert!(stream.0.borrow().writes.is_empty());
        pump.input(&scene, cancel).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        pump.input(&scene, Input::Focus(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        assert_eq!(pump.sneaking(&scene), Ok(false));
        assert!(stream.0.borrow().sent.is_empty());
        assert_eq!(stream.0.borrow().flushed, 0);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_partial_start_finishes_then_stops_while_unfocused() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for split in 1..START.len() {
        let (mut pump, stream) = pending_start(&mut scene, now);
        {
            let mut script = stream.0.borrow_mut();
            script.writes.extend([Ok(split), Ok(START.len() - split)]);
            script
                .flushes
                .extend([Err(ErrorKind::WouldBlock.into()), Ok(())]);
        }
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(stream.0.borrow().sent, START[..split]);
        pump.input(&scene, Input::Focus(false)).unwrap();
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(stream.0.borrow().sent, START);
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
        assert_eq!(pump.sneaking(&scene), Ok(false));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        check_flushed(&stream, START);
        assert_eq!(pump.sneaking(&scene), Ok(true));

        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        stream.0.borrow_mut().writes.push_back(Ok(STOP.len()));
        stream.0.borrow_mut().flushes.push_back(Ok(()));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        assert_eq!(pump.sneaking(&scene), Ok(true));
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
        check_flushed(&stream, STOP);
        assert_eq!(pump.sneaking(&scene), Ok(false));
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_stalled_stop_write_and_flush_expire_after_five_seconds() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    for flush in [false, true] {
        let (mut pump, stream) = pending_start(&mut scene, now);
        expect_flush(&mut pump, &mut scene, &stream, now, START);
        assert_eq!(pump.sneaking(&scene), Ok(true));
        let epoch = scene.epoch();
        let stop = now + Duration::from_millis(20);
        pump.input(&scene, Input::Sneak(false)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, stop, Step::Progress);
        let deadline = stop + Duration::from_secs(5);
        let before = deadline - Duration::from_millis(1);
        if flush {
            stream.0.borrow_mut().writes.push_back(Ok(STOP.len()));
            assert_eq!(pump.poll(&mut scene, before), Ok(Step::Progress));
            stream
                .0
                .borrow_mut()
                .flushes
                .push_back(Err(ErrorKind::WouldBlock.into()));
        } else {
            stream
                .0
                .borrow_mut()
                .writes
                .push_back(Err(ErrorKind::WouldBlock.into()));
        }
        assert_eq!(pump.poll(&mut scene, before), Ok(Step::Pending));
        assert_eq!(pump.sneaking(&scene), Ok(true));
        assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
        assert!(!scene.is_current(&epoch));
        assert_eq!(pump.sneaking(&scene), Err(Error::Closed));
        let script = stream.0.borrow();
        assert_eq!(script.sent, if flush { STOP } else { &[] });
        assert_eq!(script.flushed, 0);
        assert!(script.writes.is_empty() && script.flushes.is_empty());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_recapture_during_start_flush_still_stops_before_restarting() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    {
        let mut script = stream.0.borrow_mut();
        script.writes.push_back(Ok(START.len()));
        script
            .flushes
            .extend([Err(ErrorKind::WouldBlock.into()), Ok(())]);
    }
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Pending));
    assert_eq!(stream.0.borrow().sent, START);
    assert_eq!(stream.0.borrow().flushed, 0);

    // All bytes were accepted under the old capture. A new press cannot
    // erase the release required by the intervening loss of focus.
    pump.input(&scene, Input::Focus(false)).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    assert_eq!(pump.sneaking(&scene), Ok(false));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    check_flushed(&stream, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));
    for (action, held) in [(STOP, false), (START, true)] {
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, action);
        assert_eq!(pump.sneaking(&scene), Ok(held));
    }
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_replaces_an_unwritten_full_speed_step_with_a_slow_step() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let tick = Duration::from_millis(50);
    for blocked in [false, true] {
        let (mut pump, stream) = on_floor(&mut scene, now);
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
        let sampled = now + tick;
        expect_idle(&mut pump, &mut scene, &stream, sampled, Step::Progress);
        if blocked {
            stream
                .0
                .borrow_mut()
                .writes
                .push_back(Err(ErrorKind::WouldBlock.into()));
            assert_eq!(pump.poll(&mut scene, sampled), Ok(Step::Pending));
            assert!(stream.0.borrow().writes.is_empty());
        }
        assert!(stream.0.borrow().sent.is_empty());
        pump.input(&scene, Input::Sneak(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, sampled, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, sampled, START);
        assert_eq!(pump.sneaking(&scene), Ok(true));
        assert_eq!(
            pump.session(&scene).unwrap().pose().unwrap().feet,
            [0.5, 1., 0.5]
        );

        // Keep Forward held. Only the next tick can advance the original feet.
        expect_idle(&mut pump, &mut scene, &stream, sampled, Step::Pending);
        let moved = sampled + tick;
        expect_idle(&mut pump, &mut scene, &stream, moved, Step::Progress);
        let feet = [0.5_f64, 1., 0.53];
        let mut packet = vec![26, 4];
        packet.extend(feet.into_iter().flat_map(f64::to_be_bytes));
        packet.push(1);
        expect_flush(&mut pump, &mut scene, &stream, moved, &packet);
        assert_eq!(pump.session(&scene).unwrap().pose().unwrap().feet, feet);
    }
}
