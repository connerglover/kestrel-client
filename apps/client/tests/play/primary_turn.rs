//! Displayed mouse motion can precede the corresponding 50 ms look sample.
use super::*;
use winit::event::ElementState::{Pressed, Released};

struct Walk<T> {
    session: Viewport<T>,
    now: Instant,
    writes: Arc<Mutex<Vec<u8>>>,
    start: usize,
}

pub(super) fn turn(degrees: f64) -> DeviceEvent {
    DeviceEvent::MouseMotion {
        delta: (degrees / 0.15, 0.),
    }
}

fn prepare(yaw: f32, forward: bool) -> Walk<impl Read + Write> {
    let mut gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(primary::transcript);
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
    assert!(matches!(next(&mut session, now), Event::Join(_)));
    assert_eq!(next(&mut session, now), Event::Correction);
    assert_eq!(next(&mut session, now), Event::Terrain);
    assert_eq!(sample(&mut session, now), Step::Pending);
    session
        .window_event(window, &WindowEvent::Focused(true))
        .unwrap();
    session.set_captured(true).unwrap();
    let options = Options {
        eye_height: 1.25,
        observe: Some(([8, 2, 8], 300)),
        ..reconnect_options()
    };
    let center = |pixels: &[u8]| rgb(pixels, [WIDTH / 2, HEIGHT / 2, 1, 1]);
    let (empty, _) = settle(&mut gpu, &mut session, now, &options);
    phase.store(1, Ordering::Release);
    assert_eq!(next(&mut session, now), Event::Object);
    let start = writes.lock().unwrap().len();
    if forward {
        session
            .keyboard_event(window, physical_press(KeyCode::KeyW))
            .unwrap();
    }
    if yaw != 0. {
        session.device_event(&turn(yaw.into())).unwrap();
    }
    let (visible, frame) = settle(&mut gpu, &mut session, now, &options);
    assert_eq!(frame.pose.yaw, yaw);
    assert_eq!(frame.pose.feet, [8.5, 3., 8.5]);
    assert!(frame.observation.is_some());
    assert_ne!(center(&visible), center(&empty));
    assert_eq!(writes.lock().unwrap().len(), start);
    Walk {
        session,
        now,
        writes,
        start,
    }
}

impl<T: Read + Write> Walk<T> {
    fn until(&mut self, ms: u64, expected: &[u8]) {
        let tick = self.now + Duration::from_millis(ms);
        assert_eq!(sample(&mut self.session, tick), Step::Pending);
        assert_eq!(&self.writes.lock().unwrap()[self.start..], expected);
        self.start += expected.len();
    }

    // Step past the last byte of this packet, but not its separate flush.
    fn before_flush(&mut self, ms: u64, expected: &[u8]) {
        let tick = self.now + Duration::from_millis(ms);
        for _ in 0..128 {
            assert_eq!(self.session.poll(tick).unwrap(), Step::Progress);
            let written = self.writes.lock().unwrap();
            let sent = &written[self.start..];
            assert!(expected.starts_with(sent));
            if sent == expected {
                self.start = written.len();
                return;
            }
        }
        panic!("missing packet");
    }

    fn swing_after_turn(&mut self) {
        primary::click(&mut self.session, self.now + Duration::from_millis(1));
        self.until(1, &zipped(&[0x0a]));
        self.until(49, &[]);
    }
}

fn attack() -> Vec<u8> {
    zipped(&[0x02, 0xac, 0x02, 1])
}

pub(super) fn look() -> Vec<u8> {
    zipped(&[&[5][..], &1f32.to_be_bytes(), &0f32.to_be_bytes(), &[1]].concat())
}

pub(super) fn step(yaw: f64, include_look: bool) -> Vec<u8> {
    let mut body = vec![if include_look { 6 } else { 4 }];
    let (sin, cos) = yaw.to_radians().sin_cos();
    for coordinate in [8.5 - 0.10 * sin, 3., 8.5 + 0.10 * cos] {
        body.extend(coordinate.to_be_bytes());
    }
    if include_look {
        body.extend((yaw as f32).to_be_bytes());
        body.extend(0f32.to_be_bytes());
    }
    body.push(1);
    zipped(&body)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_flushes_the_displayed_turn_before_attacking_then_walks_in_the_same_tick() {
    let mut play = prepare(1., true);
    play.swing_after_turn();
    play.before_flush(50, &look());
    let tick = play.now + Duration::from_millis(50);
    assert_eq!(play.session.poll(tick).unwrap(), Step::Progress);
    assert_eq!(play.writes.lock().unwrap().len(), play.start);
    play.until(50, &[attack(), step(1., false)].concat());
    play.until(99, &[]);
    play.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_stationary_turn_covers_the_tick_without_an_extra_ground_packet() {
    let mut play = prepare(1., false);
    play.swing_after_turn();
    play.until(50, &[look(), attack()].concat());
    play.until(99, &[]);
    play.until(100, &zipped(&[3, 1]));
    play.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_second_turn_cancels_the_hit_without_delaying_the_step() {
    let mut play = prepare(1., true);
    play.swing_after_turn();
    play.session.device_event(&turn(1.)).unwrap();
    play.until(50, &step(2., true));
    play.until(99, &[]);
    play.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_primary_swing_crossing_the_movement_deadline_attacks_before_walking() {
    let mut play = prepare(0., true);
    play.until(49, &[]);
    for state in [Pressed, Released] {
        play.session
            .window_event(WindowId::dummy(), &primary::left(state))
            .unwrap();
    }
    play.before_flush(49, &zipped(&[0x0a]));
    play.until(50, &[attack(), step(0., false)].concat());
    play.until(99, &[]);
    play.session.close().unwrap();
}
