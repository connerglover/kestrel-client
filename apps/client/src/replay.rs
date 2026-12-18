//! Read-only review of local Protocol 47 play observations. No player input,
//! server connection, credentials, service provider or world simulation.
mod device;
mod export;
mod files;
mod sample;
mod stream;
mod tape;
mod window;

use crate::{
    Error,
    terrain::Terrain,
    viewport::{Options, Viewport},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
pub(crate) use stream::Playback;

type Tape = Vec<(u32, Vec<u8>)>;

struct Player {
    viewport: Viewport<Playback>,
    origin: Instant,
    now: Instant,
    duration: Duration,
}

impl Player {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, tape: Tape) -> Result<Self, Error> {
        let duration = Duration::from_millis(u64::from(tape.last().ok_or(Error::Recording)?.0));
        let terrain = Terrain::load(None, &[]).map_err(|_| Error::Recording)?;
        let origin = Instant::now();
        let viewport = Viewport::recording(device, format, terrain, Playback::new(tape), origin);
        Ok(Self {
            viewport,
            origin,
            now: origin,
            duration,
        })
    }

    fn advance(&mut self, elapsed: Duration) -> Result<(), Error> {
        let elapsed = elapsed.min(self.duration);
        let at = self.origin.checked_add(elapsed).ok_or(Error::Order)?;
        if at < self.now {
            return Err(Error::Order);
        }
        self.viewport.advance_recording(self.origin, elapsed)?;
        self.now = at;
        Ok(())
    }
}

fn options() -> Options {
    Options {
        eye_height: 1.62,
        fov_y: 0.86,
        far: 128.,
        sections: 16,
        upload: kestrel_scene::session::Budget {
            regions: 16,
            bytes: 16 << 20,
        },
        observe: None,
    }
}

/// Open an owner-selected recording or the built-in sample. When a capture
/// is requested no window or input handlers are created.
pub fn run(source: Option<PathBuf>, capture: Option<(PathBuf, u32)>) -> Result<(), Error> {
    let bytes = match source {
        Some(path) => files::load(&path)?,
        None => sample::recording(),
    };
    let tape = tape::decode(bytes)?;
    let Some((output, ms)) = capture else {
        return window::run(tape);
    };
    if ms > 600_000 {
        return Err(Error::Recording);
    }
    let (device, queue) = device::create()?;
    let mut player = Player::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb, tape)?;
    player.advance(Duration::from_millis(ms.into()))?;
    let start = Instant::now();
    let options = options();
    let size = [1280, 720];
    while start.elapsed() < Duration::from_secs(30) {
        let frame = player
            .viewport
            .capture(&queue, size, player.now, &options)?
            .ok_or(Error::Phase)?;
        if frame.encoded.settled() {
            return export::save(&output, size[0], size[1], &frame.rgba).map_err(|_| Error::Export);
        }
        if frame.encoded.gpu.deferred_bytes > options.upload.bytes {
            return Err(Error::Capacity);
        }
    }
    Err(Error::Timeout)
}
