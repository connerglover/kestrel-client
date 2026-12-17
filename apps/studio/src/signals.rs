use kestrel_runtime::{Capability, Display, Frame, MAX_MODULE_BYTES, Plugin, Worker};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

pub struct Signals {
    workers: [Option<Worker>; 2],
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
            let (file, cap) = [
                ("fps.wasm", Capability::Fps),
                ("keystrokes.wasm", Capability::Keys),
            ][i];
            let path = dir.join(file);
            if !fs::symlink_metadata(&path).ok()?.is_file() {
                return None;
            }
            let mut bytes = vec![];
            fs::File::open(path)
                .ok()?
                .take((MAX_MODULE_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .ok()?;
            let guest = Plugin::load(&bytes, cap).ok()?;
            Worker::spawn(guest).ok()
        });
        Self {
            workers,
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
        for worker in self.workers.iter_mut().flatten() {
            worker.discard_samples();
        }
    }

    pub fn available(&self) -> [bool; 2] {
        self.workers.each_ref().map(Option::is_some)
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
        for (i, slot) in self.workers.iter_mut().enumerate() {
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
