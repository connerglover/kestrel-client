//! Passive presentation of a local recording. No input is forwarded to the viewport.
use super::{Options, Player, Tape};
use crate::{
    Error,
    display::Display,
    surface::{self, Skip},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const FRAME: Duration = Duration::from_nanos(16_666_667);

// The OS may request extra paints or delay a frame. Never replay missed draws.
fn begin_frame(next: &mut Instant, now: Instant) -> bool {
    if now < *next {
        return false;
    }
    *next = now + FRAME;
    true
}

struct Clock {
    elapsed: Duration,
    last_sample: Option<Instant>,
}

impl Clock {
    // Decode through the first usable camera, including all packets at its
    // timestamp. A delayed first redraw must not skip the opening shot.
    fn prime(
        mut times: Vec<u32>,
        mut positioned: impl FnMut(Duration) -> Result<bool, Error>,
    ) -> Result<Self, Error> {
        times.dedup();
        for ms in times {
            let elapsed = Duration::from_millis(ms.into());
            if positioned(elapsed)? {
                return Ok(Self {
                    elapsed,
                    last_sample: None,
                });
            }
        }
        Err(Error::Recording)
    }

    fn sample(&mut self, now: Instant) -> Duration {
        if let Some(last) = &mut self.last_sample {
            self.elapsed += now.duration_since(*last);
            *last = now;
        }
        self.elapsed
    }

    fn pause(&mut self) {
        self.last_sample = None;
    }

    fn resume(&mut self, now: Instant) {
        self.last_sample.get_or_insert(now);
    }

    // Anchor once after loading. Later mesh updates must not slow playback.
    fn submitted(&mut self, now: Instant, settled: bool) {
        if settled {
            self.resume(now);
        }
    }
}

pub(super) fn run(tape: Tape, options: Options, name: &str) -> Result<(), Error> {
    let events = EventLoop::new().map_err(|_| Error::Device)?;
    let mut app = App {
        pending: Some((tape, options, format!("Kestrel — Offline · {name}"))),
        viewer: None,
        result: Ok(()),
    };
    events.run_app(&mut app).map_err(|_| Error::Device)?;
    app.result
}

struct App {
    pending: Option<(Tape, Options, String)>,
    viewer: Option<Viewer>,
    result: Result<(), Error>,
}

struct Viewer {
    options: Options,
    player: Player,
    display: Option<Display>,
    window: Arc<Window>,
    clock: Clock,
    next: Instant,
    resize: bool,
    occluded: bool,
    settled: bool,
    failures: u8,
}

impl Viewer {
    fn open(
        events: &ActiveEventLoop,
        tape: Tape,
        options: Options,
        title: String,
    ) -> Result<Self, Error> {
        let times = tape.iter().map(|(ms, _)| *ms).collect();
        let attrs = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(1280., 720.))
            .with_active(false);
        let window = Arc::new(events.create_window(attrs).map_err(|_| Error::Device)?);
        let display = Display::new(window.clone(), events).map_err(|_| Error::Device)?;
        let mut player = Player::new(&display.device, display.format, tape)?;
        let clock = Clock::prime(times, |elapsed| {
            player.advance(elapsed)?;
            player.viewport.has_position()
        })?;
        Ok(Self {
            options,
            player,
            display: Some(display),
            window,
            clock,
            next: Instant::now(),
            resize: false,
            occluded: false,
            settled: false,
            failures: 0,
        })
    }

    fn rebuild(&mut self, events: &ActiveEventLoop) -> Result<(), Error> {
        // Retire the old swapchain before attaching another to the same window.
        self.display = None;
        let display = Display::new(self.window.clone(), events).map_err(|_| Error::Device)?;
        self.player
            .viewport
            .rebind(&display.device, &display.queue, display.format)?;
        self.display = Some(display);
        self.resize = false;
        self.settled = false;
        Ok(())
    }

    fn drawable(&mut self) -> bool {
        let size = self.window.inner_size();
        let visible = self.display.is_some()
            && !self.occluded
            && size.width != 0
            && size.height != 0
            && self.window.is_minimized() != Some(true);
        if !visible {
            self.clock.pause();
        }
        visible
    }

    fn draw(&mut self, events: &ActiveEventLoop) -> Result<(), Error> {
        // An OS repaint can arrive even after the last frame. Defer an early
        // request to the next deadline instead of losing the repaint.
        self.settled = false;
        let now = Instant::now();
        if !self.drawable() || !begin_frame(&mut self.next, now) {
            return Ok(());
        }
        let elapsed = self.clock.sample(now);
        match self.player.advance(elapsed) {
            Err(Error::Closed) => {
                events.exit();
                return Ok(());
            }
            result => result?,
        }
        let size = self.window.inner_size().into();
        let display = self.display.as_mut().ok_or(Error::Device)?;
        if display.lost() || (self.resize && display.configure(size).is_err()) {
            return self.recover(events);
        }
        self.resize = false;
        let Ok(target) = display.target(size) else {
            return self.recover(events);
        };
        let options = &self.options;
        match self
            .player
            .viewport
            .present(&target, self.player.now, options, || {
                self.window.pre_present_notify()
            }) {
            Ok(Ok(frame)) => {
                if frame.encoded.gpu.deferred_bytes > options.upload.bytes {
                    return Err(Error::Capacity);
                }
                self.failures = 0;
                self.resize = frame.suboptimal;
                let ready = frame.encoded.settled();
                self.clock.submitted(Instant::now(), ready);
                self.settled = elapsed >= self.player.duration && !self.resize && ready;
            }
            Ok(Err(Skip::WaitingForPosition)) if elapsed >= self.player.duration => {
                return Err(Error::Recording);
            }
            // A respawn can be waiting for a later recorded correction.
            Ok(Err(Skip::WaitingForPosition)) => self.clock.resume(now),
            Ok(Err(reason @ (Skip::TimedOut | Skip::Occluded))) => {
                if reason == Skip::Occluded {
                    self.clock.pause();
                }
                self.next = now + Duration::from_millis(100);
            }
            Ok(Err(Skip::Outdated)) => self.resize = true,
            Ok(Err(Skip::Lost)) => return self.recover(events),
            Err(surface::Error::Validation) => return Err(Error::Device),
            Err(surface::Error::Viewport(error)) => return Err(error),
        }
        Ok(())
    }

    fn recover(&mut self, events: &ActiveEventLoop) -> Result<(), Error> {
        self.clock.pause();
        self.failures += 1;
        if self.failures > 3 {
            return Err(Error::Device);
        }
        self.next = Instant::now() + Duration::from_millis(100);
        if self.failures == 1
            && let Some(display) = &mut self.display
            && !display.lost()
            && display.recreate(self.window.clone()).is_ok()
        {
            self.resize = false;
            return Ok(());
        }
        self.rebuild(events)
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if events.exiting() {
            return;
        }
        events.listen_device_events(DeviceEvents::Never);
        self.result = match &mut self.viewer {
            Some(viewer) if viewer.display.is_none() => {
                viewer.occluded = false;
                viewer.rebuild(events)
            }
            Some(_) => return,
            None => self
                .pending
                .take()
                .ok_or(Error::Order)
                .and_then(|(tape, options, title)| Viewer::open(events, tape, options, title))
                .map(|viewer| self.viewer = Some(viewer)),
        };
        if self.result.is_err() {
            events.exit();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(viewer) = &mut self.viewer {
            viewer.clock.pause();
            viewer.display = None;
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if events.exiting() || id != viewer.window.id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => events.exit(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed()
                && event.physical_key == PhysicalKey::Code(KeyCode::Escape) =>
            {
                events.exit();
            }
            WindowEvent::Occluded(hidden) => {
                viewer.occluded = hidden;
                if hidden {
                    viewer.clock.pause();
                }
                viewer.settled = false;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                viewer.resize = true;
                viewer.settled = false;
            }
            WindowEvent::RedrawRequested => {
                self.result = viewer.draw(events);
                if self.result.is_err() {
                    events.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(ControlFlow::Wait);
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if events.exiting() || viewer.settled || !viewer.drawable() {
            return;
        }
        let now = Instant::now();
        if now >= viewer.next {
            viewer.window.request_redraw();
            events.set_control_flow(ControlFlow::WaitUntil(now + FRAME));
        } else {
            events.set_control_flow(ControlFlow::WaitUntil(viewer.next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_camera_waits_for_a_settled_submission_even_after_a_delayed_redraw() {
        let mut decoded = Vec::new();
        let first_pose = Duration::from_millis(135);
        let mut clock = Clock::prime(vec![0, 0, 135, 135, 136], |at| {
            decoded.push(at);
            Ok(at == first_pose)
        })
        .unwrap();
        assert_eq!(decoded, [Duration::ZERO, first_pose]);
        let late = Instant::now() + Duration::from_secs(30);
        assert_eq!(clock.sample(late), first_pose);
        clock.submitted(late, false);
        assert_eq!(clock.sample(late + FRAME), first_pose);
        clock.submitted(late + 2 * FRAME, true);
        assert_eq!(clock.sample(late + 3 * FRAME), first_pose + FRAME);
    }

    #[test]
    fn missing_camera_cannot_leave_the_clock_waiting_forever() {
        assert!(matches!(
            Clock::prime(vec![0, 600_000], |_| Ok(false)),
            Err(Error::Recording)
        ));
    }

    #[test]
    fn hiding_and_rebuilding_hold_the_last_sample_until_visible_again() {
        let mut clock = Clock::prime(vec![0, 16], |_| Ok(true)).unwrap();
        let start = Instant::now();
        clock.submitted(start, true);
        assert_eq!(clock.sample(start + FRAME), FRAME);
        // A normal submission must not subtract the time spent rendering.
        clock.submitted(start + FRAME + Duration::from_millis(5), true);
        assert_eq!(clock.sample(start + 2 * FRAME), 2 * FRAME);
        clock.pause();
        clock.pause();
        let restored = start + Duration::from_secs(600);
        assert_eq!(clock.sample(restored), 2 * FRAME);
        clock.submitted(restored, true);
        assert_eq!(clock.sample(restored + FRAME), 3 * FRAME);
    }

    #[test]
    fn extra_redraws_and_late_wakes_cannot_burst_or_exceed_sixty_frames_per_second() {
        let start = Instant::now();
        let mut next = start;
        for frame in 0..60 {
            let now = start + FRAME * frame;
            assert!(begin_frame(&mut next, now));
            assert!(!begin_frame(&mut next, now));
            assert!(!begin_frame(
                &mut next,
                now + FRAME - Duration::from_nanos(1)
            ));
        }
        assert!(next >= start + Duration::from_secs(1));
        let restored = start + Duration::from_secs(30);
        assert!(begin_frame(&mut next, restored));
        assert!(!begin_frame(&mut next, restored));
        assert_eq!(next, restored + FRAME);
    }
}
