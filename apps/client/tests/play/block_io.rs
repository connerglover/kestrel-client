//! A targeted block use is a single frame, even with a sword equipped.
use super::*;
use block_use::{equip, options, request, transcript};
use item_use::right;
use primary_io::Limited;
use std::{cell::Cell, rc::Rc};
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_blur_cancels_before_first_byte_and_finishes_every_prefix_without_release() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (inner, phase, writes) = staged_fixture(transcript);
    let mut account = Limited {
        inner,
        remaining: Rc::new(Cell::new(Some(usize::MAX))),
    };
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
    let options = options();
    let frame = request();
    let mut offset = writes.lock().unwrap().len();

    // Each new press also checks that cancellation or completion preserved
    // the previous frame boundary on this continuous encrypted stream.
    for accepted in 0..=frame.len() {
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        settle(&mut gpu, &mut session, now, &options);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);

        account.remaining.set(Some(accepted));
        session.window_event(window, &right(Pressed)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        // An incomplete frame must actually reach WouldBlock. At the end
        // the full frame fits exactly and there must be no second write.
        assert_eq!(
            account.remaining.get(),
            (accepted == frame.len()).then_some(0),
            "cut at {accepted}"
        );
        assert_eq!(writes.lock().unwrap()[offset..], frame[..accepted]);
        session
            .window_event(window, &WindowEvent::Focused(false))
            .unwrap();
        assert!(!session.is_captured());
        account.remaining.set(Some(usize::MAX));
        assert_eq!(sample(&mut session, now), Step::Pending);
        let expected = if accepted == 0 { 0 } else { frame.len() };
        assert_eq!(
            writes.lock().unwrap()[offset..],
            frame[..expected],
            "blur after {accepted} bytes"
        );
        offset += expected;
        session.window_event(window, &right(Released)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(writes.lock().unwrap().len(), offset);
    }
    session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_zero_byte_stall_does_not_survive_either_sneak_transition() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (inner, phase, writes) = staged_fixture(transcript);
    let mut account = Limited {
        inner,
        remaining: Rc::new(Cell::new(Some(usize::MAX))),
    };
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
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    assert!(session.is_captured());
    let options = options();
    let offset = writes.lock().unwrap().len();
    let mut expected = Vec::new();
    for (state, action) in [(Pressed, 0), (Released, 1)] {
        settle(&mut gpu, &mut session, now, &options);
        account.remaining.set(Some(0));
        session.window_event(window, &right(Pressed)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(account.remaining.get(), None);
        assert_eq!(writes.lock().unwrap()[offset..], expected);

        // Shift changes the eye height. The stale target must already be
        // gone when the stream recovers, before any terrain change.
        let mut shift = physical_press(KeyCode::ShiftLeft);
        shift.state = state;
        session.keyboard_event(window, shift).unwrap();
        account.remaining.set(Some(usize::MAX));
        assert_eq!(sample(&mut session, now), Step::Pending);
        expected.extend(zipped(&[0x0b, 0x42, action, 0]));
        assert_eq!(writes.lock().unwrap()[offset..], expected);

        if state == Released {
            // Keep right held when the server removes the wall. Only a
            // fresh press can start using the sword in air.
            phase.store(3, Ordering::Release);
            assert_eq!(next(&mut session, now), Event::Terrain);
        }
        settle(&mut gpu, &mut session, now, &options);
        for button in [Pressed, Released] {
            session.window_event(window, &right(button)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(writes.lock().unwrap()[offset..], expected);
        }
    }
    for (button, bytes) in [
        (Pressed, item_use::start()),
        (Released, item_use::release()),
    ] {
        session.window_event(window, &right(button)).unwrap();
        assert_eq!(sample(&mut session, now), Step::Pending);
        expected.extend(bytes);
        assert_eq!(writes.lock().unwrap()[offset..], expected);
    }
    session.close().unwrap();
}
