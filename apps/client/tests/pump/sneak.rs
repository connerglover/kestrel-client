use super::*;

// Entity Action for the player assigned by JOIN, with zero jump boost.
const START: &[u8] = &[4, 0x0b, 66, 0, 0];
const STOP: &[u8] = &[4, 0x0b, 66, 1, 0];

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_sends_one_action_per_focused_transition() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Sneak(true)).unwrap();
    pump.input(&scene, Input::Focus(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.sneaking(&scene), Ok(false));

    for (held, action) in [(true, START), (false, STOP)] {
        pump.input(&scene, Input::Sneak(held)).unwrap();
        pump.input(&scene, Input::Sneak(held)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, action);
        assert_eq!(pump.sneaking(&scene), Ok(held));
        pump.input(&scene, Input::Sneak(held)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    }
    pump.close(&mut scene).unwrap();
    assert_eq!(pump.sneaking(&scene), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_slows_held_forward_until_release() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();

    let mut z = 0.5;
    for (held, action, ticks, distance) in [(true, START, 2, 0.03), (false, STOP, 1, 0.10)] {
        pump.input(&scene, Input::Sneak(held)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, action);
        for _ in 0..ticks {
            now += Duration::from_millis(49);
            expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
            now += Duration::from_millis(1);
            expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
            z += distance;
            let feet = [0.5_f64, 1., z];
            let mut packet = vec![26, 4];
            packet.extend(feet.into_iter().flat_map(f64::to_be_bytes));
            packet.push(1);
            expect_flush(&mut pump, &mut scene, &stream, now, &packet);
            assert_eq!(pump.session(&scene).unwrap().pose().unwrap().feet, feet);
            assert_eq!(pump.sneaking(&scene), Ok(held));
        }
    }
}

const RESPAWN: &[u8] = b"\x0c\x07\0\0\0\0\x01\0\x04flat";
const TICK: Duration = Duration::from_millis(50);

fn expect_new_life(pump: &mut Pump<Stream>, scene: &mut Scene, stream: &Stream, now: Instant) {
    stream.0.borrow_mut().reads.push_back(Ok(RESPAWN));
    assert_eq!(next(pump, scene, now), Event::Respawn);
    assert_eq!(pump.sneaking(scene), Ok(false));
    assert_eq!(
        pump.session(scene).unwrap().readiness(),
        Readiness::WaitingPosition
    );
    pump.input(scene, Input::Sneak(true)).unwrap();
    expect_idle(pump, scene, stream, now, Step::Pending);

    stream.0.borrow_mut().reads.push_back(Ok(&CORRECTION));
    assert_eq!(next(pump, scene, now), Event::Correction);
    let mut ack = CORRECTION;
    ack[1] = 6;
    expect_flush(pump, scene, stream, now, &ack);
    assert_eq!(pump.session(scene).unwrap().readiness(), Readiness::Ready);
    pump.input(scene, Input::Focus(true)).unwrap();
    expect_idle(pump, scene, stream, now, Step::Pending);
    expect_idle(pump, scene, stream, now + TICK, Step::Progress);
    expect_flush(pump, scene, stream, now + TICK, &[2, 3, 1]);
    expect_idle(pump, scene, stream, now + TICK, Step::Pending);
    assert_eq!(pump.sneaking(scene), Ok(false));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_respawn_clears_flushed_stance_and_held_movement() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    stream.0.borrow_mut().writes.push_back(Ok(START.len()));
    stream.0.borrow_mut().flushes.push_back(Ok(()));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    assert_eq!(pump.sneaking(&scene), Ok(false));
    assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
    check_flushed(&stream, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));

    // Same dimension, no death packet. Respawn alone must clear the stance.
    expect_new_life(&mut pump, &mut scene, &stream, now);
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now + TICK, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now + TICK, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_cannot_start_while_dead_or_awaiting_respawn() {
    const DEAD: &[u8] = &[10, 6, 0, 0, 0, 0, 17, 0, 0, 0, 0];
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    // Death keeps focus for the respawn key, but retires the prior stance.
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));
    stream.0.borrow_mut().reads.push_back(Ok(DEAD));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Vitals);
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Dead);
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.sneaking(&scene), Ok(false));

    pump.input(&scene, Input::RequestRespawn).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, &[2, 0x16, 0]);
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now + TICK, Step::Pending);
    expect_new_life(&mut pump, &mut scene, &stream, now + TICK);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_requires_a_fresh_press_after_footing_returns() {
    const AIR: &[u8] = &[10, 0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const STONE: &[u8] = &[10, 0x23, 0, 0, 0, 0, 0, 0, 0, 0, 16];
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    // Lose support before the pending action has written its first byte.
    pump.input(&scene, Input::Sneak(true)).unwrap();
    stream.0.borrow_mut().reads.push_back(Ok(AIR));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Terrain);
    assert_eq!(
        pump.session(&scene).unwrap().readiness(),
        Readiness::Unsupported
    );
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert_eq!(pump.sneaking(&scene), Ok(false));

    stream.0.borrow_mut().reads.push_back(Ok(STONE));
    assert_eq!(next(&mut pump, &mut scene, now), Event::Terrain);
    assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
    pump.input(&scene, Input::Focus(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));
}

fn check_interruption(event: Event, lost: &'static [u8], restored: &'static [u8]) {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for restore_before_idle in [false, true] {
        let now = Instant::now();
        let (mut pump, stream) = on_floor(&mut scene, now);
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::Sneak(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, START);
        assert_eq!(pump.sneaking(&scene), Ok(true));

        stream.0.borrow_mut().reads.push_back(Ok(lost));
        assert_eq!(next(&mut pump, &mut scene, now), event);
        assert_eq!(
            pump.session(&scene).unwrap().readiness(),
            Readiness::Unsupported
        );
        // Even a recovery before the next idle read must preserve the stop.
        if restore_before_idle {
            stream.0.borrow_mut().reads.push_back(Ok(restored));
            assert_eq!(next(&mut pump, &mut scene, now), event);
        }
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        assert_eq!(pump.sneaking(&scene), Ok(true));
        expect_flush(&mut pump, &mut scene, &stream, now, STOP);
        assert_eq!(pump.sneaking(&scene), Ok(false));

        if !restore_before_idle {
            // A press while control is unavailable cannot be saved for later.
            pump.input(&scene, Input::Sneak(true)).unwrap();
            expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
            stream.0.borrow_mut().reads.push_back(Ok(restored));
            assert_eq!(next(&mut pump, &mut scene, now), event);
        }
        assert_eq!(pump.session(&scene).unwrap().readiness(), Readiness::Ready);
        pump.input(&scene, Input::Focus(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        assert_eq!(pump.sneaking(&scene), Ok(false));
        pump.input(&scene, Input::Sneak(false)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
        pump.input(&scene, Input::Sneak(true)).unwrap();
        expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
        expect_flush(&mut pump, &mut scene, &stream, now, START);
        assert_eq!(pump.sneaking(&scene), Ok(true));
        pump.close(&mut scene).unwrap();
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_stops_on_floor_loss_and_needs_a_fresh_press() {
    // Block Change at (0, 0, 0) directly below the starting pose.
    check_interruption(
        Event::Terrain,
        &[10, 0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        &[10, 0x23, 0, 0, 0, 0, 0, 0, 0, 0, 16],
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_sneak_stops_on_remote_camera_and_needs_a_fresh_press() {
    check_interruption(Event::Camera, &[2, 0x43, 67], &[2, 0x43, 66]);
}
