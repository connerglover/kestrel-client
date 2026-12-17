//! Post-authentication transport for the trusted host. T is a protected byte
//! stream supplied by the session service. This module never opens sockets,
//! authenticates an account, or exposes a raw write method to extensions.
use crate::{
    Error, Progress,
    play::{Event, Session},
};
use kestrel_protocol::admission::{ExpectedProfile, Reply};
use kestrel_scene::{Palette, session::Scene};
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
    last_poll: Instant,
}

/// Owns one connection. The caller must poll on the trusted host and call
/// close on local cancellation, before replacing the player or scene.
/// EOF, peer disconnect and errors close automatically.
pub struct Pump<T>(Option<Live<T>>);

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
        Self(Some(Live {
            stream,
            session: Session::new(scene, framing),
            buffer: Box::new([0; READ_SIZE]),
            unread: 0..0,
            sending: None,
            last_frame: now,
            last_poll: now,
        }))
    }

    pub fn session(&self, scene: &Scene) -> Result<&Session, Error> {
        let live = self.0.as_ref().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        Ok(&live.session)
    }

    pub fn publish(
        &mut self,
        scene: &mut Scene,
        budget: usize,
        material: impl Fn(u16) -> Option<u8>,
        palette: &Palette,
    ) -> Result<Progress, Error> {
        self.0
            .as_mut()
            .ok_or(Error::Closed)?
            .session
            .publish(scene, budget, material, palette)
    }

    pub fn close(&mut self, scene: &mut Scene) -> Result<(), Error> {
        let mut live = self.0.take().ok_or(Error::Closed)?;
        live.session.close(scene)
    }

    /// At most one nonblocking adapter call and one decoded event per poll.
    /// Never apply an old epoch's input or write its queued replies.
    pub fn poll(&mut self, scene: &mut Scene, now: Instant) -> Result<Step, Error> {
        let live = self.0.as_mut().ok_or(Error::Closed)?;
        let result = live.step(scene, now);
        if result.is_err() || matches!(result, Ok(Step::Eof | Step::Event(Event::Disconnect))) {
            // A decoder error can already have retired the epoch. Preserve
            // the original error and never reset a newer scene in its place.
            let _ = self.close(scene);
        }
        result
    }
}

fn attempt<T>(op: std::io::Result<T>) -> Result<Option<T>, Error> {
    match op {
        Ok(value) => Ok(Some(value)),
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => Ok(None),
        Err(e) => Err(kestrel_protocol::Error::from(e).into()),
    }
}

impl<T: Read + Write> Live<T> {
    fn step(&mut self, scene: &mut Scene, now: Instant) -> Result<Step, Error> {
        self.session.check(scene)?;
        if now < self.last_poll {
            return Err(Error::Order);
        }
        self.last_poll = now;
        if now.duration_since(self.last_frame) >= IDLE {
            return Err(Error::Timeout);
        }
        if let Some(out) = &mut self.sending {
            if now.duration_since(out.started) >= WRITE_LIMIT {
                return Err(Error::Timeout);
            }
            if out.offset < out.bytes.len() {
                let remaining = &out.bytes[out.offset..];
                match attempt(self.stream.write(remaining))? {
                    None => return Ok(Step::Pending),
                    Some(0) => return Err(kestrel_protocol::Error::Io(ErrorKind::WriteZero).into()),
                    Some(n) if n <= remaining.len() => out.offset += n,
                    _ => return Err(Error::Order),
                }
            } else {
                if attempt(self.stream.flush())?.is_none() {
                    return Ok(Step::Pending);
                }
                self.sending = None;
            }
            return Ok(Step::Progress);
        }
        if self.unread.is_empty() {
            match attempt(self.stream.read(&mut self.buffer[..]))? {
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
        let event = self.session.ingest(scene, &mut bytes)?;
        self.unread.start = self.unread.end - bytes.len();
        let Some(event) = event else {
            return Ok(Step::Progress);
        };
        self.last_frame = now;
        if event != Event::Disconnect {
            self.sending = self.session.take_reply(scene)?.map(|bytes| Sending {
                bytes,
                offset: 0,
                started: now,
            });
        }
        Ok(Step::Event(event))
    }
}
