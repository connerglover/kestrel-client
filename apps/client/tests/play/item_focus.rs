//! Trusted right-button transitions with a server-equipped sword.
use super::item_use::{equip, release, right, start};
use super::*;
use winit::event::ElementState::{Pressed, Released};

struct Equipped<T> {
    gpu: Offscreen,
    session: Viewport<T>,
    window: WindowId,
    phase: Arc<AtomicUsize>,
    now: Instant,
    writes: Arc<Mutex<Vec<u8>>>,
    offset: usize,
}

fn focused() -> Equipped<impl Read + Write> {
    let gpu = Offscreen::new().unwrap();
    let window = WindowId::dummy();
    let (mut account, phase, writes) = staged_fixture(|| {
        let mut phases = item_use::transcript();
        // Change distant terrain without touching the player's support.
        for state in [16, 0] {
            phases.push(zipped(
                &[&[0x23][..], &packed([12, 4, 14]), &[state]].concat(),
            ));
        }
        phases
    });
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
    let offset = writes.lock().unwrap().len();
    Equipped {
        gpu,
        session,
        window,
        phase,
        now,
        writes,
        offset,
    }
}

impl<T: Read + Write> Equipped<T> {
    fn draw(&mut self) {
        let options = Options {
            observe: None,
            ..reconnect_options()
        };
        settle(&mut self.gpu, &mut self.session, self.now, &options);
    }

    fn capture(&mut self) {
        self.session.set_captured(true).unwrap();
        assert!(self.session.is_captured());
        self.draw();
    }

    fn event(&mut self, event: WindowEvent) {
        self.session.window_event(self.window, &event).unwrap();
    }

    #[track_caller]
    fn expect(&mut self, expected: &[u8]) {
        // Poll before the first scheduled movement packet.
        assert_eq!(sample(&mut self.session, self.now), Step::Pending);
        let bytes = self.writes.lock().unwrap();
        assert_eq!(&bytes[self.offset..], expected);
        self.offset = bytes.len();
    }

    fn terrain(&mut self, phase: usize) {
        self.phase.store(phase, Ordering::Release);
        assert_eq!(next(&mut self.session, self.now), Event::Terrain);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_only_tracks_fresh_right_edges_from_the_captured_window() {
    let mut play = focused();
    let other = WindowId::from(u64::from(play.window) ^ 1);
    play.event(right(Pressed));
    play.capture();
    play.event(right(Pressed));
    play.expect(&[]);
    play.event(right(Released));
    play.session.window_event(other, &right(Pressed)).unwrap();
    play.expect(&[]);
    for state in [Pressed, Released] {
        play.session
            .device_event(&DeviceEvent::Button { button: 2, state })
            .unwrap();
        play.expect(&[]);
    }

    play.event(right(Pressed));
    play.expect(&start());
    play.draw();
    play.session.window_event(other, &right(Released)).unwrap();
    play.session
        .device_event(&DeviceEvent::Button {
            button: 2,
            state: Released,
        })
        .unwrap();
    play.event(primary::left(Released));
    play.event(right(Pressed));
    play.expect(&[]);
    play.event(right(Released));
    play.expect(&release());
    play.event(right(Released));
    play.expect(&[]);
    play.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_blur_cancels_unwritten_start_and_releases_active_use_once() {
    let mut play = focused();
    play.capture();
    play.event(right(Pressed));
    play.event(WindowEvent::Focused(false));
    assert!(!play.session.is_captured());
    // Regaining capture before the next poll cannot revive a queued start.
    play.event(WindowEvent::Focused(true));
    play.capture();
    play.event(right(Pressed));
    play.expect(&[]);
    play.event(right(Released));
    play.event(right(Pressed));
    play.expect(&start());

    play.event(WindowEvent::Focused(false));
    assert!(!play.session.is_captured());
    play.expect(&release());
    play.event(WindowEvent::Focused(true));
    play.capture();
    play.event(right(Pressed));
    play.event(right(Released));
    play.expect(&[]);

    play.event(right(Pressed));
    play.expect(&start());
    play.event(WindowEvent::Occluded(true));
    assert!(!play.session.is_captured());
    play.expect(&release());
    play.event(right(Released));
    play.expect(&[]);
    play.session.close().unwrap();
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_item_use_stale_frames_block_presses_but_never_swallow_releases() {
    let mut play = focused();
    play.session.set_captured(true).unwrap();
    assert!(play.session.is_captured());
    play.event(right(Pressed));
    play.expect(&[]);
    play.draw();
    play.event(right(Pressed));
    play.expect(&[]);
    play.event(right(Released));
    play.terrain(2);
    play.event(right(Pressed));
    play.expect(&[]);
    play.draw();
    play.event(right(Pressed));
    play.expect(&[]);
    play.event(right(Released));
    play.event(right(Pressed));
    play.expect(&start());
    play.terrain(3);
    play.expect(&[]);
    play.event(right(Released));
    play.expect(&release());
    play.draw();
    play.event(right(Pressed));
    play.expect(&start());
    play.session
        .device_event(&DeviceEvent::MouseMotion { delta: (30., 0.) })
        .unwrap();
    play.event(right(Released));
    play.expect(&release());
    play.event(right(Pressed));
    play.expect(&[]);
    play.draw();
    play.event(right(Pressed));
    play.event(right(Released));
    play.expect(&[]);
    play.session.close().unwrap();
}
