//! A targeted use cannot count as an idle reconnect, even at unchanged feet.
use super::*;
use block_use::{equip, options, request, transcript};
use item_use::right;
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_invalidates_an_idle_trial_across_later_stationary_flushes() {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let idle = zipped(&[3, 1]);
    let tick = Duration::from_millis(50);
    for interact in [false, true] {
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
        session.begin_trial().unwrap();
        let now = Instant::now();
        equip(&mut session, now, &phase);
        session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        session.set_captured(true).unwrap();
        assert!(session.is_captured());
        let offset = writes.lock().unwrap().len();
        let settled = now + tick;
        assert_eq!(sample(&mut session, settled), Step::Pending);
        assert_eq!(writes.lock().unwrap()[offset..], idle);
        settle(&mut gpu, &mut session, settled, &options());

        let mut expected = idle.clone();
        if interact {
            session.window_event(window, &right(Pressed)).unwrap();
            assert_eq!(sample(&mut session, settled), Step::Pending);
            expected.extend(request());
            assert_eq!(writes.lock().unwrap()[offset..], expected);
            session.window_event(window, &right(Released)).unwrap();
        }
        for due in [settled + tick, settled + tick + tick] {
            assert_eq!(sample(&mut session, due), Step::Pending);
            expected.extend_from_slice(&idle);
            assert_eq!(writes.lock().unwrap()[offset..], expected);
        }
        let report = session.close_trial().unwrap();
        assert_eq!(report.is_some(), !interact);
        if let Some(idle) = report {
            assert_eq!((idle.held_ticks, idle.steps), (0, 0));
            assert_eq!(idle.final_feet, idle.spawn.feet);
        }
    }
}
