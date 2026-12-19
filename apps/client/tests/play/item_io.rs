//! A sword press is cancellable until the peer accepts its first byte.
use super::*;
use item_use::{equip, release, right, start, transcript};
use primary_io::Limited;
use std::{cell::Cell, rc::Rc};
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_blur_drops_unwritten_press_or_completes_one_use_and_release_at_every_cut() {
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

    let options = Options {
        observe: None,
        ..reconnect_options()
    };
    let press = start();
    let pair = [press.as_slice(), &release()].concat();
    let mut offset = writes.lock().unwrap().len();
    // Keep one stream throughout so each next press also checks alignment
    // after the previous cancellation or short write.
    for accepted in 0..pair.len() {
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
        if accepted >= press.len() {
            // At the frame boundary blur itself triggers release. For a
            // later cut, let button-up start release while still focused.
            assert_eq!(writes.lock().unwrap()[offset..], press);
            let event = if accepted == press.len() {
                WindowEvent::Focused(false)
            } else {
                right(Released)
            };
            session.window_event(window, &event).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
        }
        assert_eq!(account.remaining.get(), None, "no stall at {accepted}");
        assert_eq!(writes.lock().unwrap()[offset..], pair[..accepted]);
        if accepted != press.len() {
            session
                .window_event(window, &WindowEvent::Focused(false))
                .unwrap();
        }
        assert!(!session.is_captured());
        account.remaining.set(Some(usize::MAX));
        assert_eq!(sample(&mut session, now), Step::Pending);
        let expected = if accepted == 0 { 0 } else { pair.len() };
        assert_eq!(
            writes.lock().unwrap()[offset..],
            pair[..expected],
            "blur after {accepted} bytes"
        );
        offset += expected;

        // While the button was held, blur alone had to schedule release.
        // A later button-up from the unfocused window must not duplicate it.
        if accepted <= press.len() {
            session.window_event(window, &right(Released)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(writes.lock().unwrap().len(), offset);
        }
    }
    session.close().unwrap();
}
