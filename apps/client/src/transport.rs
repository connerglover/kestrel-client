//! Diagnostic observer transport. Host input never generates player packets.
use crate::{
    Error, Progress,
    controls::Key,
    play::{Event, Readiness, Session},
    trial::Report,
};
use kestrel_protocol::{
    admission::{ExpectedProfile, Reply},
    pose::Pose,
};
use kestrel_scene::session::Scene;
use std::{
    io::{ErrorKind, Read, Write},
    ops::Range,
    time::{Duration, Instant},
};

// Host policy, independent of the render clock. Dribbled bytes must not
// extend a deadline. Only a completed inbound packet resets the idle timer.
const IDLE: Duration = Duration::from_secs(30);
const WRITE_LIMIT: Duration = Duration::from_secs(5);
const READ_SIZE: usize = 16 * 1024;

/// Trusted host events only. No plugin-facing bindings.
pub enum Input {
    Focus(bool),
    Key(Key, bool),
    Look(f32, f32),
    /// Physical Left Shift. Independent of the Right Shift menu shortcut.
    Sneak(bool),
    /// Physical number row. Slot zero corresponds to Digit1.
    SelectSlot(u8),
    /// Trusted wheel movement. Positive offsets advance in number-key order.
    ScrollSlot(i8),
    RequestRespawn,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Event(Event),
    /// Buffered work or a short transfer. Poll again within the host budget.
    Progress,
    /// No progress. Wait for readiness or the next deadline.
    Pending,
    /// Peer closed cleanly between frames. No session may be reused.
    Eof,
}

struct Sending {
    bytes: Vec<u8>,
    offset: usize,
    started: Instant,
}
struct Live<T> {
    stream: T,
    session: Session,
    buffer: Box<[u8; READ_SIZE]>,
    unread: Range<usize>,
    sending: Option<Sending>,
    last_frame: Instant,
    // An active stream of unrelated packets cannot stand in for a position.
    waiting_position: Option<Instant>,
    // Displacement belongs to the current life. It cannot cancel or shorten
    // the first position wait after a join or respawn.
    waiting_correction: Option<Instant>,
    last_poll: Instant,
}
/// Owns one connection. The caller must poll on the trusted host and call
/// close on local cancellation, before replacing the player or scene.
/// EOF, peer disconnect and errors close automatically.
pub struct Pump<T> {
    live: Option<Live<T>>,
}

impl<T: Read + Write> Pump<T> {
    /// After service authorization and stream protection, check the selected
    /// profile before touching the scene. The host must enforce a whole-login
    /// deadline during this synchronous step. Reads must not skip buffered
    /// bytes when transitioning to nonblocking play I/O.
    pub fn admit(
        scene: &mut Scene,
        mut stream: T,
        profile: ExpectedProfile<'_>,
        now: Instant,
    ) -> Result<Self, Error> {
        let Reply::ProfileMatched(framing) = profile.read_reply(&mut stream)? else {
            return Err(Error::Closed);
        };
        Ok(Self::start(scene, stream, framing, now))
    }

    pub(crate) fn start(
        scene: &mut Scene,
        stream: T,
        framing: kestrel_protocol::framing::Framing,
        now: Instant,
    ) -> Self {
        Self {
            live: Some(Live {
                stream,
                session: Session::new(scene, framing),
                buffer: Box::new([0; READ_SIZE]),
                unread: 0..0,
                sending: None,
                last_frame: now,
                waiting_position: None,
                waiting_correction: None,
                last_poll: now,
            }),
        }
    }
    pub(crate) fn begin_trial(&mut self, scene: &Scene) -> Result<(), Error> {
        self.session(scene)?;
        Err(Error::Phase)
    }
    pub(crate) fn take_trial(&mut self) -> Option<Report> {
        None
    }
    pub(crate) fn close_trial(&mut self, scene: &mut Scene) -> Result<Option<Report>, Error> {
        self.close(scene)?;
        Ok(None)
    }
    pub fn session(&self, scene: &Scene) -> Result<&Session, Error> {
        let live = self.live.as_ref().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        Ok(&live.session)
    }

    pub fn sneaking(&self, scene: &Scene) -> Result<bool, Error> {
        self.session(scene)?;
        Ok(false)
    }
    pub fn display_pose(&self, scene: &Scene) -> Result<Option<Pose>, Error> {
        Ok(self.session(scene)?.pose())
    }
    pub fn input(&mut self, scene: &Scene, _input: Input) -> Result<(), Error> {
        self.session(scene)?;
        Ok(())
    }
    pub fn present(
        &mut self,
        scene: &mut Scene,
        queue: &wgpu::Queue,
        budget: usize,
        terrain: &crate::terrain::Terrain,
    ) -> Result<Progress, Error> {
        self.live
            .as_mut()
            .ok_or(Error::Closed)?
            .session
            .present(scene, queue, budget, terrain)
    }

    pub fn close(&mut self, scene: &mut Scene) -> Result<(), Error> {
        let mut live = self.live.take().ok_or(Error::Closed)?;
        live.session.close(scene)
    }

    /// At most one nonblocking adapter call and one decoded event per poll.
    /// Never apply an old epoch's input or write its queued replies.
    pub fn poll(&mut self, scene: &mut Scene, now: Instant) -> Result<Step, Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        let result = live.step(scene, now, now);
        let ended = matches!(result, Ok(Step::Eof | Step::Event(Event::Disconnect)));
        if result.is_err() || ended {
            // A decoder error can already have retired the epoch. Preserve
            // the original error and never reset a newer scene in its place.
            let _ = self.close(scene);
        }
        result
    }
}

impl Pump<crate::replay::Playback> {
    // Recorded gaps are independent of network timeouts. All I/O is local
    // and immediate. Only the presentation clock advances between records.
    pub(crate) fn replay_until(
        &mut self,
        scene: &mut Scene,
        origin: Instant,
        elapsed: Duration,
    ) -> Result<(), Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        while let Some(at) = live.stream.pending().filter(|at| *at <= elapsed) {
            live.stream.advance(at);
            let received = origin.checked_add(at).ok_or(Error::Order)?;
            // A read never crosses a packet boundary. Drain all events at
            // this timestamp and their local replies before advancing.
            loop {
                match live.step(scene, origin, received)? {
                    Step::Pending => break,
                    Step::Eof | Step::Event(Event::Disconnect) => return Err(Error::Closed),
                    _ => {}
                }
            }
            if live.session.partial_frame() || live.stream.pending().is_some_and(|t| t <= at) {
                return Err(Error::Recording);
            }
        }
        Ok(())
    }
}

fn attempt_send<T>(op: std::io::Result<T>) -> Result<Option<T>, Error> {
    match op {
        Ok(value) => Ok(Some(value)),
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(None),
        Err(e) => Err(kestrel_protocol::Error::from(e).into()),
    }
}

impl<T: Read + Write> Live<T> {
    fn step(&mut self, scene: &mut Scene, now: Instant, received: Instant) -> Result<Step, Error> {
        self.session.check(scene)?;
        if now < self.last_poll {
            return Err(Error::Order);
        }
        self.last_poll = now;
        if self
            .sending
            .as_ref()
            .is_some_and(|out| now.duration_since(out.started) >= WRITE_LIMIT)
            || now.duration_since(self.last_frame) >= IDLE
            || self
                .waiting_position
                .is_some_and(|at| now.duration_since(at) >= IDLE)
            || self
                .waiting_correction
                .is_some_and(|at| now.duration_since(at) >= IDLE)
        {
            return Err(Error::Timeout);
        }
        if let Some(out) = &mut self.sending {
            if out.offset < out.bytes.len() {
                let remaining = &out.bytes[out.offset..];
                match attempt_send(self.stream.write(remaining))? {
                    None => return Ok(Step::Pending),
                    Some(0) => return Err(kestrel_protocol::Error::Io(ErrorKind::WriteZero).into()),
                    Some(n) if n <= remaining.len() => out.offset += n,
                    _ => return Err(Error::Order),
                }
            } else {
                if attempt_send(self.stream.flush())?.is_none() {
                    return Ok(Step::Pending);
                }
                self.sending = None;
            }
            return Ok(Step::Progress);
        }
        if self.unread.is_empty() {
            match attempt_send(self.stream.read(&mut self.buffer[..]))? {
                None => return Ok(Step::Pending),
                Some(0) if self.session.partial_frame() => {
                    return Err(kestrel_protocol::Error::Io(ErrorKind::UnexpectedEof).into());
                }
                Some(0) => return Ok(Step::Eof),
                Some(n) if n <= READ_SIZE => self.unread = 0..n,
                _ => return Err(Error::Order),
            }
        }
        let mut bytes = &self.buffer[self.unread.clone()];
        let event = self.session.ingest_at(scene, &mut bytes, received)?;
        self.unread.start = self.unread.end - bytes.len();
        let Some(event) = event else {
            return Ok(Step::Progress);
        };
        self.last_frame = now;
        match event {
            Event::Join(_) | Event::Respawn => {
                self.waiting_position.get_or_insert(now);
                self.waiting_correction = None;
            }
            Event::Correction => {
                self.waiting_position = None;
                self.waiting_correction = None;
            }
            Event::Impulse | Event::Sleeping | Event::Riding | Event::Vitals => {
                // Death or entering a bed/vehicle ends a displacement wait.
                // Only a positioned, living, unsuspended player needs it.
                if self.session.readiness() == Readiness::WaitingCorrection {
                    self.waiting_correction.get_or_insert(now);
                } else {
                    self.waiting_correction = None;
                }
            }
            _ => {}
        }
        if event != Event::Disconnect {
            let reply = match event {
                Event::Join(_) => Some(self.session.client_settings()?),
                _ => self.session.take_reply(scene)?,
            };
            self.sending = reply.map(|bytes| Sending {
                bytes,
                offset: 0,
                started: now,
            });
        }
        Ok(Step::Event(event))
    }
}
