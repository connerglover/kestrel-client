//! Trusted window events on an encrypted, actor-free walk fixture.
use super::*;
use winit::event::{
    DeviceId, ElementState,
    ElementState::{Pressed, Released},
    MouseButton,
    MouseButton::{Left, Right},
};

struct Walk<T> {
    gpu: Offscreen,
    session: Viewport<T>,
    window: WindowId,
    now: Instant,
    writes: Arc<Mutex<Vec<u8>>>,
    start: usize,
}

fn focused_walk(record_trial: bool) -> Walk<impl Read + Write> {
    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, _gate, writes) = walk_fixture();
    let mut session = viewport::connect(
        window,
        gpu.device(),
        capture::FORMAT,
        Terrain::load(None, &[]).unwrap(),
        &mut account,
        Instant::now() + Duration::from_secs(15),
    )
    .unwrap();
    if record_trial {
        session.begin_trial().unwrap();
    }
    let now = Instant::now();
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    for event in [Event::Correction, Event::Terrain, Event::Terrain] {
        assert_eq!(next(&mut session, now), event);
    }
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    let start = writes.lock().unwrap().len();
    Walk {
        gpu,
        session,
        window,
        now,
        writes,
        start,
    }
}

impl<T: Read + Write> Walk<T> {
    fn draw(&mut self) {
        let options = Options {
            observe: None,
            ..reconnect_options()
        };
        settle(&mut self.gpu, &mut self.session, self.now, &options);
    }

    fn mouse(&mut self, window: WindowId, button: MouseButton, state: ElementState) {
        let event = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button,
            state,
        };
        self.session.window_event(window, &event).unwrap();
    }

    fn capture_click(&mut self) {
        assert!(!self.session.is_captured());
        self.draw();
        // The host forwards the event before granting pointer capture.
        self.mouse(self.window, Left, Pressed);
        self.session.set_captured(true).unwrap();
        assert!(self.session.is_captured());
        self.draw();
    }

    fn expect_swings(&mut self, total: usize) {
        // Stay before the first movement deadline so every byte is attributable.
        self.now += Duration::from_millis(1);
        assert_eq!(sample(&mut self.session, self.now), Step::Pending);
        let written = self.writes.lock().unwrap();
        assert_eq!(&written[self.start..], zipped(&[0x0a]).repeat(total));
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_capture_click_requires_a_new_left_press_in_the_play_window() {
    let mut walk = focused_walk(false);
    let window = walk.window;
    let other = WindowId::from(u64::from(window) ^ 1);
    walk.capture_click();
    walk.expect_swings(0);
    // Raw input is not tied to this window. Neither a duplicate release
    // nor a separate button press may rearm the captured button.
    for state in [Released, Pressed, Released] {
        walk.session
            .device_event(&DeviceEvent::Button { button: 1, state })
            .unwrap();
    }
    walk.mouse(other, Left, Released);
    walk.mouse(window, Right, Released);
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.mouse(window, Left, Released);
    walk.mouse(other, Left, Pressed);
    walk.mouse(window, Right, Pressed);
    walk.mouse(window, Right, Released);
    walk.expect_swings(0);

    for count in 1..=2 {
        walk.draw();
        walk.mouse(window, Left, Pressed);
        walk.expect_swings(count);
        walk.draw();
        walk.mouse(window, Left, Pressed);
        walk.expect_swings(count);
        walk.mouse(window, Left, Released);
        walk.expect_swings(count);
    }
    walk.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_capture_loss_cancels_an_unpolled_press_and_requires_a_new_one() {
    use winit::dpi::PhysicalSize;

    let mut walk = focused_walk(false);
    let window = walk.window;
    walk.capture_click();
    for (count, loss) in [
        WindowEvent::Focused(false),
        WindowEvent::Occluded(true),
        WindowEvent::Resized(PhysicalSize::new(900, 600)),
    ]
    .into_iter()
    .enumerate()
    {
        walk.draw();
        walk.mouse(window, Left, Released);
        walk.mouse(window, Left, Pressed);
        walk.session.window_event(window, &loss).unwrap();
        assert!(!walk.session.is_captured());
        walk.mouse(window, Left, Released);
        walk.mouse(window, Left, Pressed);
        walk.mouse(window, Left, Released);
        walk.session
            .window_event(window, &WindowEvent::Occluded(false))
            .unwrap();
        walk.session
            .window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        // Recapture before the pump runs. A queued press cannot migrate
        // into the next capture even when focus is restored immediately.
        walk.capture_click();
        walk.mouse(window, Left, Pressed);
        walk.expect_swings(count);
        walk.mouse(window, Left, Released);
        walk.mouse(window, Left, Pressed);
        walk.expect_swings(count + 1);
    }
    walk.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_press_requires_a_draw_and_cannot_be_replayed_after_a_turn() {
    let mut walk = focused_walk(false);
    let window = walk.window;
    // Even if a host grants capture early, there is no presented view yet.
    walk.session.set_captured(true).unwrap();
    assert!(walk.session.is_captured());
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.draw();
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.mouse(window, Left, Released);

    // A failed readback must retire the previously usable frame.
    let failed = walk
        .session
        .capture(walk.gpu.queue(), [0, 1], walk.now, &reconnect_options());
    assert!(matches!(
        failed,
        Err(Error::Readback(kestrel_scene::readback::Error::Dimensions))
    ));
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.mouse(window, Left, Released);
    walk.draw();

    // Encoding alone cannot authorize input, even when the draw settled.
    {
        let target = kestrel_scene::readback::Target::new(
            walk.gpu.device(),
            capture::FORMAT,
            [WIDTH as u32, HEIGHT as u32],
        )
        .unwrap();
        let mut encoder = walk
            .gpu
            .device()
            .create_command_encoder(&Default::default());
        let frame = walk
            .session
            .encode(
                walk.gpu.queue(),
                &mut encoder,
                target.view(),
                walk.now,
                &reconnect_options(),
            )
            .unwrap()
            .unwrap();
        assert!(frame.settled());
    }
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.mouse(window, Left, Released);
    walk.draw();

    // The new direction has not been drawn. Repainting must not turn a
    // press consumed against the stale view into a delayed action.
    walk.session
        .device_event(&DeviceEvent::MouseMotion { delta: (30., 0.) })
        .unwrap();
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.draw();
    walk.mouse(window, Left, Pressed);
    walk.expect_swings(0);
    walk.mouse(window, Left, Released);
    walk.mouse(window, Left, Pressed);
    walk.mouse(window, Left, Released);
    walk.expect_swings(1);
    walk.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_capture_preserves_the_idle_trial_but_a_fresh_click_invalidates_it() {
    for act in [false, true] {
        let mut walk = focused_walk(true);
        walk.capture_click();
        walk.mouse(walk.window, Left, Released);
        if act {
            walk.mouse(walk.window, Left, Pressed);
            walk.mouse(walk.window, Left, Released);
        }
        walk.expect_swings(usize::from(act));
        let due = walk.now + Duration::from_millis(50);
        assert_eq!(sample(&mut walk.session, due), Step::Pending);
        assert_eq!(walk.session.close_trial().unwrap().is_some(), !act);
    }
}
