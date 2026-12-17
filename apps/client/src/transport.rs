//! Post-authentication transport for the trusted host. T is a protected byte
//! stream supplied by the session service. This module never opens sockets,
//! authenticates an account, or exposes a raw write method to extensions.
use crate::{
    Error, Progress,
    controls::{Controls, Key},
    play::{Event, Session},
    trial::{Report, Trial},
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
const EVENT_BUDGET: u8 = 16;
const READ_SIZE: usize = 16 * 1024;
const SAMPLE: Duration = Duration::from_millis(50);
const REFRESH: Duration = Duration::from_secs(1);

/// Trusted host events only. No plugin-facing bindings.
pub enum Input {
    Focus(bool),
    Key(Key, bool),
    Look(f32, f32),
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
    prediction: Option<Pose>,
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
    last_sample: Instant,
    last_position: Instant,
    controls: Controls,
    trial: Option<Box<Trial>>,
    incoming: u8,
}

/// Owns one connection. The caller must poll on the trusted host and call
/// close on local cancellation, before replacing the player or scene.
/// EOF, peer disconnect and errors close automatically.
pub struct Pump<T> {
    live: Option<Live<T>>,
    finished: Option<Box<Report>>,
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
                last_poll: now,
                last_sample: now,
                last_position: now,
                controls: Controls::default(),
                trial: None,
                incoming: 0,
            }),
            finished: None,
        }
    }

    pub(crate) fn begin_trial(&mut self, scene: &Scene) -> Result<(), Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        if live.trial.is_some()
            || live.session.dimension().is_some()
            || !live.unread.is_empty()
            || live.session.partial_frame()
        {
            return Err(Error::Phase);
        }
        live.trial = Some(Box::default());
        Ok(())
    }

    pub(crate) fn take_trial(&mut self) -> Option<Report> {
        self.finished.take().map(|report| *report)
    }

    pub(crate) fn close_trial(&mut self, scene: &mut Scene) -> Result<Option<Report>, Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        let clean =
            live.sending.is_none() && live.unread.is_empty() && !live.session.partial_frame();
        let trial = live.trial.take();
        self.close(scene)?;
        Ok(trial.filter(|_| clean).and_then(|t| t.finish()))
    }

    pub fn session(&self, scene: &Scene) -> Result<&Session, Error> {
        let live = self.live.as_ref().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        Ok(&live.session)
    }

    /// Render the latest turn without sampling input or publishing a new
    /// position. A partially written step already owns its sampled angles.
    pub fn display_pose(&self, scene: &Scene) -> Result<Option<Pose>, Error> {
        let live = self.live.as_ref().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        let Some(pose) = live.session.pose() else {
            return Ok(None);
        };
        let base = live
            .sending
            .as_ref()
            .and_then(|s| s.prediction)
            .unwrap_or(pose);
        let (yaw, pitch) = live.controls.pending_look();
        Ok(Some(crate::step::turn(
            Pose {
                feet: pose.feet,
                ..base
            },
            yaw,
            pitch,
        )))
    }

    pub fn input(&mut self, scene: &Scene, input: Input) -> Result<(), Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        if let Some(trial) = &mut live.trial {
            trial.input(&input);
        }
        match input {
            Input::Focus(focused) => {
                live.controls.focus(focused);
                // Once a prefix is written we must finish the frame. Drop
                // unsent movement only, never a protocol acknowledgement.
                if !focused
                    && live
                        .sending
                        .as_ref()
                        .is_some_and(|s| s.prediction.is_some() && s.offset == 0)
                {
                    live.sending = None;
                }
            }
            Input::Key(key, held) => live.controls.key(key, held),
            Input::Look(yaw, pitch) => live.controls.look(yaw, pitch),
        }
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
        let result = live.step(scene, now);
        let ended = matches!(result, Ok(Step::Eof | Step::Event(Event::Disconnect)));
        if ended && let Some(trial) = live.trial.take() {
            self.finished = trial.finish().map(Box::new);
        }
        if result.is_err() || ended {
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
    // Give inbound corrections priority. Under continuous traffic also
    // allow one sample at a frame boundary after 16 complete events.
    fn sample(&mut self, now: Instant) -> Result<(), Error> {
        if self.session.partial_frame() || now.duration_since(self.last_sample) < SAMPLE {
            return Ok(());
        }
        self.last_sample = now;
        self.incoming = 0;
        let refresh = now.duration_since(self.last_position) >= REFRESH;
        // With no known support there is no safe movement packet yet.
        // Keep the pending turn visible across ticks until it can be sent.
        let Some(intent) = self.controls.intent() else {
            return Ok(());
        };
        if let Some(trial) = &mut self.trial {
            trial.sample(intent.forward);
        }
        if let Some((bytes, next)) = self.session.walk(intent, refresh)? {
            self.controls.clear_look();
            self.sending = Some(Sending {
                bytes,
                offset: 0,
                started: now,
                prediction: Some(next),
            });
        }
        Ok(())
    }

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
                if let Some(next) = out.prediction {
                    // A stalled frame can span multiple ticks. Drop elapsed
                    // samples instead of sending another step on this poll.
                    if now.duration_since(self.last_sample) >= SAMPLE {
                        self.last_sample = now;
                    }
                    if self.session.pose().is_some_and(|old| old.feet != next.feet)
                        || out.started.duration_since(self.last_position) >= REFRESH
                    {
                        self.last_position = now;
                    }
                    self.session.predicted(next);
                    if let Some(trial) = &mut self.trial {
                        trial.flushed(next);
                    }
                }
                self.sending = None;
                // A burst of keepalives can occupy every event boundary.
                // Give controls a turn only once the reply fully flushed.
                if self.incoming >= EVENT_BUDGET {
                    self.sample(now)?;
                }
            }
            return Ok(Step::Progress);
        }
        if self.unread.is_empty() {
            match attempt(self.stream.read(&mut self.buffer[..]))? {
                None => {
                    self.sample(now)?;
                    return Ok(if self.sending.is_some() {
                        Step::Progress
                    } else {
                        Step::Pending
                    });
                }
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
        if let Some(trial) = &mut self.trial {
            trial.event(event, self.session.pose());
        }
        if event == Event::Respawn {
            self.controls.reset_held();
        } else if event == Event::Correction {
            // The peer's orientation supersedes unsampled local turns.
            self.controls.clear_look();
        }
        if matches!(event, Event::Correction | Event::Respawn) {
            self.last_position = now;
            self.last_sample = now;
            // A delayed correction acknowledgement must not immediately
            // trigger movement ahead of the next inbound update.
            self.incoming = 0;
        } else {
            self.incoming = self.incoming.saturating_add(1);
        }
        if event != Event::Disconnect {
            self.sending = self.session.take_reply(scene)?.map(|bytes| Sending {
                prediction: None,
                bytes,
                offset: 0,
                started: now,
            });
            if self.sending.is_none() && self.incoming >= EVENT_BUDGET {
                self.sample(now)?;
            }
        }
        Ok(Step::Event(event))
    }
}
