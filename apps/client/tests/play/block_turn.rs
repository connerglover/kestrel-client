//! Hold the displayed block hit at its original feet until the look is sent.
use super::*;
use block_use::{STONE, equip, options, transcript};
use item_use::{SWORD, right};
use primary_turn::{look, step, turn};
use winit::event::ElementState::{Pressed, Released};

enum Action {
    Hold,
    TurnAgain,
    PressAgain,
}

fn poll_through_flush<T: Read + Write>(
    session: &mut Viewport<T>,
    now: Instant,
    writes: &Mutex<Vec<u8>>,
    start: usize,
    expected: &[u8],
) {
    for _ in 0..128 {
        assert_eq!(session.poll(now).unwrap(), Step::Progress);
        let bytes = writes.lock().unwrap();
        assert!(expected.starts_with(&bytes[start..]));
        if &bytes[start..] == expected {
            drop(bytes);
            assert_eq!(session.poll(now).unwrap(), Step::Progress);
            assert_eq!(&writes.lock().unwrap()[start..], expected);
            return;
        }
    }
    panic!("missing frame");
}

fn check_turn(action: Action) {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(transcript);
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    let now = Instant::now();
    equip(&mut session, now, &phase);
    let start = writes.lock().unwrap().len();
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    session
        .keyboard_event(window, physical_press(KeyCode::KeyW))
        .unwrap();
    session.device_event(&turn(1.)).unwrap();
    let (_, frame) = settle(&mut gpu, &mut session, now, &options());
    assert_eq!(frame.pose.yaw, 1.);
    assert_eq!(frame.pose.feet, [8.5, 3., 8.5]);
    assert_eq!(frame.camera.eye, [8.5, 4.5, 8.5]);
    session.window_event(window, &right(Pressed)).unwrap();

    let tick = |ms| now + Duration::from_millis(ms);
    assert_eq!(sample(&mut session, tick(49)), Step::Pending);
    assert_eq!(writes.lock().unwrap().len(), start);
    let expected = if matches!(action, Action::TurnAgain) {
        // The second turn still intersects stone. It cannot authorize a
        // replacement hit or fall back to untargeted use of the sword.
        session.device_event(&turn(1.)).unwrap();
        step(2., true)
    } else {
        // On the north face at z=10 the local x coordinate is
        // 0.5 - 1.5*tan(1 degree), just below the eighth sixteenth.
        let hit = zipped(&[&[0x08][..], &packed(STONE), &[2], SWORD, &[7, 8, 0]].concat());
        let mut expected = [look(), hit].concat();
        if matches!(action, Action::PressAgain) {
            // Stop immediately after flushing the first use. Its look
            // changed the server yaw, but the displayed feet are unchanged
            // and W still has a step due at this same instant.
            poll_through_flush(&mut session, tick(50), &writes, start, &expected);
            session.window_event(window, &right(Released)).unwrap();
            session.window_event(window, &right(Pressed)).unwrap();
        }
        expected.extend(step(1., false));
        expected
    };
    poll_through_flush(&mut session, tick(50), &writes, start, &expected);
    assert_eq!(session.poll(tick(50)).unwrap(), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[start..], expected);
    session.window_event(window, &right(Released)).unwrap();
    assert_eq!(sample(&mut session, tick(99)), Step::Pending);
    assert_eq!(&writes.lock().unwrap()[start..], expected);
    session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_sends_the_displayed_look_then_face_hit_then_step_in_one_tick() {
    check_turn(Action::Hold);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_second_turn_cancels_the_unsent_hit_and_preserves_movement() {
    check_turn(Action::TurnAgain);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_second_press_cannot_starve_a_due_step_or_reuse_the_old_feet() {
    check_turn(Action::PressAgain);
}
