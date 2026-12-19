//! A physical press cannot migrate between air and a block or survive replacement.
use super::*;
use item_use::right;
use winit::event::ElementState::{Pressed, Released};

#[test]
#[ignore = "requires wgpu"]
fn gpu_block_use_cannot_follow_a_changed_or_replaced_target() {
    let (mut account, phase, writes) = staged_fixture(|| {
        let mut stages = block_use::transcript();
        let wall = stages[2].clone();
        let air = stages[3].clone();
        stages.truncate(3);
        for mut update in [air.clone(), wall.clone(), [air, wall].concat()] {
            let tail = update.split_off(1);
            stages.push(update);
            stages.push(tail);
        }
        stages
    });
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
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
    block_use::equip(&mut session, now, &phase);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let options = block_use::options();
    let center = |pixels: &[u8]| rgb(pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
    let (initial, _) = settle(&mut gpu, &mut session, now, &options);
    let offset = writes.lock().unwrap().len();
    let mut expected = Vec::<u8>::new();
    // Wall removed, wall added, then removal and identical replacement
    // without an intervening draw. The last two frames look the same.
    for (prefix, updates, wall) in [(3, 1, false), (5, 1, true), (7, 2, true)] {
        session.window_event(window, &right(Pressed)).unwrap();
        phase.store(prefix, Ordering::Release);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
        phase.store(prefix + 1, Ordering::Release);
        for _ in 0..updates {
            assert_eq!(next(&mut session, now), Event::Terrain);
        }
        let (pixels, _) = settle(&mut gpu, &mut session, now, &options);
        assert_eq!(center(&pixels) == center(&initial), wall);
        assert_eq!(sample(&mut session, now), Step::Pending);
        assert_eq!(&writes.lock().unwrap()[offset..], expected);
        for state in [Pressed, Released] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            assert_eq!(&writes.lock().unwrap()[offset..], expected);
        }

        // A fresh press is routed against the new image and its exact target.
        let (start, release) = if wall {
            (block_use::request(), Vec::new())
        } else {
            (item_use::start(), item_use::release())
        };
        for (state, bytes) in [(Pressed, start), (Released, release)] {
            session.window_event(window, &right(state)).unwrap();
            assert_eq!(sample(&mut session, now), Step::Pending);
            expected.extend(bytes);
            assert_eq!(&writes.lock().unwrap()[offset..], expected);
        }
    }
    session.close().unwrap();
}
