use kestrel_runtime::{Capability, Display, Frame, Plugin, Worker, bundled::GUESTS, package};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[cfg(test)]
#[path = "../../../crates/runtime/tests/support/bundled.rs"]
mod guest_fixture;
#[cfg(test)]
pub(super) use guest_fixture::fixture;

pub struct Signals {
    workers: [Option<Worker>; 2],
    session_fps: Option<Worker>,
    pub fps: Option<u16>,
    pub keys: Option<u8>,
    start: Instant,
    frames: u32,
    pub input: Frame,
}
impl Signals {
    pub fn load(dir: &Path, visible: [bool; 2]) -> Self {
        let workers = std::array::from_fn(|i| {
            if !visible[i] {
                return None;
            }
            let pin = &GUESTS[i];
            let bytes = pin.read_verified(dir).ok()?;
            let guest = Plugin::load(&bytes, pin.capability).ok()?;
            Worker::spawn(guest).ok()
        });
        Self {
            workers,
            ..Self::disabled()
        }
    }
    pub fn disabled() -> Self {
        Self {
            workers: [None, None],
            session_fps: None,
            fps: None,
            keys: None,
            start: Instant::now(),
            frames: 0,
            input: Frame::default(),
        }
    }
    pub fn reset(&mut self) {
        self.frames = 0;
        self.start = Instant::now();
        self.input = Frame::default();
        self.keys = None;
        self.fps = None;
        for worker in self
            .workers
            .iter_mut()
            .flatten()
            .chain(&mut self.session_fps)
        {
            worker.discard_samples();
        }
    }

    pub fn available(&self) -> [bool; 2] {
        [
            self.session_fps.is_some() || self.workers[0].is_some(),
            self.workers[1].is_some(),
        ]
    }
    pub fn activate(
        &mut self,
        package: &package::Package<'_>,
    ) -> Result<(), kestrel_runtime::Error> {
        self.session_fps = Some(Worker::spawn(Plugin::load(
            package.module(),
            Capability::Fps,
        )?)?);
        self.fps = None;
        if let Some(worker) = &mut self.workers[0] {
            worker.discard_samples();
        }
        Ok(())
    }
    pub fn reload(&mut self, dir: &Path, visible: [bool; 2]) {
        let mut fresh = Self::load(dir, visible);
        if visible[0] {
            fresh.session_fps = self.session_fps.take();
        }
        *self = fresh;
    }
    pub fn session_active(&self) -> bool {
        self.session_fps.is_some()
    }
    pub fn presented(&mut self) {
        self.frames = self.frames.saturating_add(1);
        let elapsed = self.start.elapsed();
        if elapsed >= Duration::from_millis(250) {
            self.input.fps = (self.frames as f64 / elapsed.as_secs_f64()).round() as u16;
            self.start = Instant::now();
            self.frames = 0;
        }
    }
    pub fn focus(&mut self, on: bool) {
        self.input.focused = on;
        if !on {
            self.input.actions = 0;
            self.keys = None
        }
        self.update()
    }
    pub fn update(&mut self) {
        if let Some(worker) = &mut self.session_fps {
            match worker.submit(self.input).and_then(|()| worker.poll()) {
                Ok(Some(Display::Fps(f))) => self.fps = Some(f),
                Ok(None) => {}
                _ => {
                    self.session_fps = None;
                    self.fps = None;
                    eprintln!("FPS plugin suspended. Using the bundled display if available.");
                }
            }
        }
        for (i, slot) in self.workers.iter_mut().enumerate() {
            if i == 0 && self.session_fps.is_some() {
                continue;
            }
            if let Some(worker) = slot {
                match worker.submit(self.input).and_then(|()| worker.poll()) {
                    Ok(Some(Display::Fps(f))) => self.fps = Some(f),
                    Ok(Some(Display::Keys(k))) => self.keys = Some(k),
                    Ok(None) => {}
                    Err(_) => {
                        *slot = None;
                        if i == 0 {
                            self.fps = None
                        } else {
                            self.keys = None
                        }
                    }
                }
            }
        }
    }
}
