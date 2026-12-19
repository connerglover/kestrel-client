//! Post-authentication transport for the trusted host. T is a protected byte
//! stream supplied by the session service. This module never opens sockets,
//! authenticates an account, or exposes a raw write method to extensions.
mod item;
mod primary;
mod use_kind;
mod use_motion;
use crate::{
    Error, Progress,
    controls::{Controls, Key},
    play::{Event, Readiness, Session},
    trial::{Report, Trial},
};
use item::Use;
use kestrel_protocol::{
    admission::{ExpectedProfile, Reply},
    pose::Pose,
};
use kestrel_scene::session::Scene;
use primary::Click;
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

#[derive(Clone, Copy)]
struct Motion {
    pose: Pose,
    // A displayed turn may need to precede an attack at the same feet.
    // This packet doesn't spend the ordinary walking sample.
    look_only: bool,
}

#[derive(Clone, Copy)]
enum SendKind {
    Reply,
    Respawn,
    Movement(Motion),
    /// A zero-byte stall. Check for incoming changes before retrying.
    RecheckMovement(Motion),
    Selection(u8),
    Sneak(bool),
    Primary,
    UseItem,
    ReleaseItem,
}

struct Sending {
    kind: SendKind,
    bytes: Vec<u8>,
    offset: usize,
    started: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Life {
    Active,
    // A ride or bed stay can last longer than a correction timeout.
    Suspended,
    Displaced(Instant),
    Dead,
    Requested,
    Writing,
    Awaiting(Instant),
}

impl Life {
    fn alive(self) -> bool {
        matches!(self, Self::Active | Self::Suspended | Self::Displaced(_))
    }
}

#[derive(Clone, Copy)]
struct PendingSlot {
    slot: u8,
    // Retained after a zero-byte stall, even when retargeted.
    started: Option<Instant>,
}

#[derive(Default)]
struct Sneak {
    held: bool,
    flushed: bool,
    // Once a start is on the wire, even a quick refocus must first stop it.
    must_stop: bool,
    stalled: Option<Instant>,
}

struct Live<T> {
    stream: T,
    session: Session,
    buffer: Box<[u8; READ_SIZE]>,
    unread: Range<usize>,
    sending: Option<Sending>,
    // Replacing an unstarted movement cannot restart the write deadline.
    withdrawn: Option<Instant>,
    last_frame: Instant,
    // An active stream of unrelated packets cannot stand in for a position.
    waiting_position: Option<Instant>,
    last_poll: Instant,
    last_sample: Instant,
    last_position: Instant,
    controls: Controls,
    sneak: Sneak,
    // Remember a discrete input turn across a partially buffered packet,
    // including when a due movement resets the incoming event count.
    drain_actions: bool,
    pending_slot: Option<PendingSlot>,
    click: Option<Click>,
    item: Use,
    // A host that polls only once per movement interval still needs to
    // service both input kinds. Alternate when both are due on every turn.
    last_was_movement: bool,
    // A pinned press may run before a due step, but the next press must
    // wait until that step reaches the wire, even across zero-byte stalls.
    movement_owed: bool,
    life: Life,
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
                withdrawn: None,
                last_frame: now,
                waiting_position: None,
                last_poll: now,
                last_sample: now,
                last_position: now,
                controls: Controls::default(),
                sneak: Sneak::default(),
                drain_actions: false,
                pending_slot: None,
                click: None,
                item: Use::Idle,
                last_was_movement: false,
                movement_owed: false,
                life: Life::Active,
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

    /// Last fully flushed action for this life. Server acceptance is separate.
    pub fn sneaking(&self, scene: &Scene) -> Result<bool, Error> {
        let live = self.live.as_ref().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        Ok(live.sneak.flushed)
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
            .and_then(|s| match s.kind {
                SendKind::Movement(motion) | SendKind::RecheckMovement(motion) => Some(motion.pose),
                _ => None,
            })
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
            Input::Focus(true) if matches!(live.life, Life::Suspended | Life::Displaced(_)) => {}
            Input::Focus(focused) => {
                live.controls.focus(focused);
                if !focused {
                    live.cancel_click();
                    live.stop_use();
                    live.release_sneak();
                    live.pending_slot = None;
                    live.withdrawn = None;
                    match live.life {
                        Life::Requested => live.life = Life::Dead,
                        Life::Writing if live.sending.as_ref().is_some_and(|s| s.offset == 0) => {
                            live.sending = None;
                            live.life = Life::Dead;
                        }
                        _ => {}
                    }
                }
                // Once a prefix is written we must finish the frame. Drop
                // unsent player input only, never a protocol acknowledgement.
                if !focused
                    && live.sending.as_ref().is_some_and(|s| {
                        matches!(
                            s.kind,
                            SendKind::Movement(_)
                                | SendKind::RecheckMovement(_)
                                | SendKind::Selection(_)
                        ) && s.offset == 0
                    })
                {
                    live.sending = None;
                }
            }
            Input::RequestRespawn => {
                if live.life == Life::Dead && live.controls.intent().is_some() {
                    live.life = Life::Requested;
                }
            }
            Input::Sneak(false) => live.release_sneak(),
            Input::Sneak(true) => {
                if !live.sneak.held && live.can_act() {
                    live.cancel_click();
                    live.cancel_unwritten_use();
                    live.withdraw_movement();
                    live.sneak.held = true;
                }
            }
            _ if live.life != Life::Active || !live.session.walking_permitted() => {}
            Input::SelectSlot(slot) => live.select_slot(slot)?,
            Input::ScrollSlot(offset) => {
                // Rotate from the latest intent, even if a previous selection
                // hasn't flushed. An unknown starting slot is not slot zero.
                let writing = live.sending.as_ref().and_then(|s| match s.kind {
                    SendKind::Selection(slot) => Some(slot),
                    _ => None,
                });
                let pending = live.pending_slot.map(|p| p.slot);
                if let Some(base) = pending.or(writing).or(live.session.selected_slot()) {
                    let slot = (i16::from(base) + i16::from(offset)).rem_euclid(9) as u8;
                    live.select_slot(slot)?;
                }
            }
            Input::Key(key, held) => {
                let before = live.controls.intent();
                live.controls.key(key, held);
                if before != live.controls.intent() {
                    live.withdraw_movement();
                }
            }
            Input::Look(yaw, pitch) => {
                let before = live.controls.pending_look();
                live.controls.look(yaw, pitch);
                if before != live.controls.pending_look() {
                    live.cancel_click();
                    live.cancel_unwritten_use();
                }
            }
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
        let result = live.step(scene, now, now);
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
    fn release_sneak(&mut self) {
        if !self.sneak.held {
            return;
        }
        self.sneak.held = false;
        self.cancel_click();
        self.cancel_unwritten_use();
        self.withdraw_movement();
        if let Some(out) = &self.sending
            && matches!(out.kind, SendKind::Sneak(true))
        {
            if out.offset == 0 {
                self.sending = None;
            } else {
                self.sneak.must_stop = true;
            }
        }
        self.sneak.must_stop |= self.sneak.flushed;
        if !self.sneak.must_stop {
            self.sneak.stalled = None;
        }
    }

    fn action_waiting(&self) -> bool {
        self.click.is_some()
            || self.item.waiting()
            || self.pending_slot.is_some()
            || self.sneak.must_stop
            || self.sneak.held != self.sneak.flushed
    }

    fn sample_due(&self) -> bool {
        self.incoming >= EVENT_BUDGET
            || (self.drain_actions && self.unread.is_empty() && self.action_waiting())
    }

    fn withdraw_movement(&mut self) {
        if let Some(out) = &self.sending
            && out.offset == 0
            && let SendKind::Movement(motion) | SendKind::RecheckMovement(motion) = out.kind
            && let Some(base) = self.session.pose()
        {
            // Keep the clamped turn and any look since sampling. A server
            // correction or capture release can still discard both.
            let next = motion.pose;
            self.controls
                .look(next.yaw - base.yaw, next.pitch - base.pitch);
            self.withdrawn = Some(out.started);
            self.sending = None;
        }
    }

    fn select_slot(&mut self, slot: u8) -> Result<(), Error> {
        if slot >= 9 || !self.can_act() {
            return Ok(());
        }
        if self.session.selected_slot() != Some(slot) {
            self.cancel_click();
            self.stop_use();
        }
        if let Some(out) = &mut self.sending
            && let SendKind::Selection(previous) = out.kind
        {
            if out.offset != 0 {
                // Even a reversal must follow the partially written frame.
                self.pending_slot = (slot != previous).then_some(PendingSlot {
                    slot,
                    started: None,
                });
            } else if Some(slot) == self.session.selected_slot() {
                self.sending = None;
            } else if slot != previous {
                out.bytes = self.session.selection_request(slot)?;
                out.kind = SendKind::Selection(slot);
            }
        } else {
            let started = self.pending_slot.and_then(|p| p.started);
            self.pending_slot = (Some(slot) != self.session.selected_slot())
                .then_some(PendingSlot { slot, started });
        }
        Ok(())
    }

    fn can_act(&self) -> bool {
        self.life == Life::Active
            && self.controls.intent().is_some()
            && self.session.readiness() == Readiness::Ready
    }

    // Give inbound corrections priority. Under continuous traffic also
    // allow one sample at a frame boundary after 16 complete events.
    fn sample(&mut self, now: Instant) -> Result<(), Error> {
        if self.session.partial_frame() {
            return Ok(());
        }
        self.drain_actions = !self.unread.is_empty() && self.action_waiting();
        if self.item.releasing() {
            self.sample_use(now)?;
            return Ok(());
        }
        // A required release can run even after capture or support is lost.
        // Drain buffered server overrides before starting a new stance.
        if self.sneak.must_stop || (self.sneak.held && !self.sneak.flushed) {
            let held = !self.sneak.must_stop;
            if held && !self.unread.is_empty() {
                // A full-speed step must never overtake this press.
                return Ok(());
            }
            self.sending = Some(Sending {
                kind: SendKind::Sneak(held),
                bytes: self.session.sneak_request(held)?,
                offset: 0,
                started: self.sneak.stalled.take().unwrap_or(now),
            });
            self.incoming = 0;
            self.drain_actions = false;
            return Ok(());
        }
        // Encode only at a frame boundary with current negotiated compression.
        // A correction, keepalive or partial write always finishes first.
        if self.life == Life::Requested {
            self.sending = Some(Sending {
                kind: SendKind::Respawn,
                bytes: self.session.respawn_request()?,
                offset: 0,
                started: now,
            });
            self.life = Life::Writing;
            self.incoming = 0;
            return Ok(());
        }
        // Drain buffered server changes before sending a selection, even
        // across the event budget. Never delay the next movement deadline.
        if self.unread.is_empty()
            && (self.last_was_movement || now.duration_since(self.last_sample) < SAMPLE)
            && let Some(PendingSlot { slot, started }) = self.pending_slot.take()
            && self.can_act()
        {
            self.sending = Some(Sending {
                kind: SendKind::Selection(slot),
                bytes: self.session.selection_request(slot)?,
                offset: 0,
                started: started.unwrap_or(now),
            });
            self.incoming = 0;
            return Ok(());
        }
        let pinned = self.item.aimed() && !self.movement_owed;
        if pinned && !self.unread.is_empty() {
            return Ok(());
        }
        if self.item.waiting()
            && !self.movement_owed
            && (pinned || self.last_was_movement || now.duration_since(self.last_sample) < SAMPLE)
            && self.sample_use(now)?
        {
            return Ok(());
        }
        // Finish a swing's pinned follow-up before walking away from the
        // displayed pose. New presses still alternate with due movement.
        let follow_up = self.click.is_some_and(Click::attacking);
        if follow_up && !self.unread.is_empty() {
            return Ok(());
        }
        if self.unread.is_empty()
            && (follow_up
                || self.last_was_movement
                || now.duration_since(self.last_sample) < SAMPLE)
            && self.sample_click(now)?
        {
            return Ok(());
        }
        if self.life != Life::Active || now.duration_since(self.last_sample) < SAMPLE {
            return Ok(());
        }
        let look_only = (self.click.is_some_and(Click::attacking) || pinned)
            && self
                .controls
                .intent()
                .is_some_and(|i| i.forward != 0. || i.right != 0.);
        if !look_only {
            self.last_sample = now;
        }
        self.incoming = 0;
        let refresh = !look_only && now.duration_since(self.last_position) >= REFRESH;
        let started = self.withdrawn.take().unwrap_or(now);
        // With no known support there is no safe movement packet yet.
        // Keep the pending turn visible across ticks until it can be sent.
        let Some(intent) = self.controls.intent() else {
            return Ok(());
        };
        if let Some(trial) = &mut self.trial {
            trial.sample(intent.forward);
        }
        let intent = if look_only {
            crate::controls::Intent {
                forward: 0.,
                right: 0.,
                ..intent
            }
        } else if self.sneak.flushed {
            intent.sneaking()
        } else {
            intent
        };
        let intent = if matches!(self.item, Use::Held { .. }) {
            use_motion::using_item(intent)
        } else {
            intent
        };
        if let Some((bytes, next)) = self.session.walk(intent, refresh)? {
            self.controls.clear_look();
            self.sending = Some(Sending {
                bytes,
                offset: 0,
                started,
                kind: SendKind::Movement(Motion {
                    pose: next,
                    look_only,
                }),
            });
        }
        Ok(())
    }

    fn step(&mut self, scene: &mut Scene, now: Instant, received: Instant) -> Result<Step, Error> {
        self.session.check(scene)?;
        if now < self.last_poll {
            return Err(Error::Order);
        }
        self.last_poll = now;
        self.expire_click(now);
        self.expire_use(now);
        if self.item.timed_out(now)
            || self
                .pending_slot
                .and_then(|p| p.started)
                .is_some_and(|t| now.duration_since(t) >= WRITE_LIMIT)
            || self
                .sneak
                .stalled
                .is_some_and(|t| now.duration_since(t) >= WRITE_LIMIT)
            || self
                .sending
                .as_ref()
                .is_some_and(|out| now.duration_since(out.started) >= WRITE_LIMIT)
            || now.duration_since(self.last_frame) >= IDLE
            || self
                .waiting_position
                .is_some_and(|start| now.duration_since(start) >= IDLE)
            || matches!(self.life, Life::Awaiting(sent) | Life::Displaced(sent) if now.duration_since(sent)>=IDLE)
        {
            return Err(Error::Timeout);
        }
        if let Some(out) = &mut self.sending
            && !matches!(out.kind, SendKind::RecheckMovement(_))
        {
            if out.offset < out.bytes.len() {
                let remaining = &out.bytes[out.offset..];
                match attempt_send(self.stream.write(remaining))? {
                    None => {
                        // No bytes committed. Give a new server override a
                        // chance to cancel this choice before we retry it.
                        // Re-encode under the latest compression on resample.
                        if out.offset == 0
                            && matches!(
                                out.kind,
                                SendKind::Primary | SendKind::UseItem | SendKind::ReleaseItem
                            )
                        {
                            self.sending = None;
                        } else if out.offset == 0
                            && let SendKind::Selection(slot) = out.kind
                        {
                            self.pending_slot = Some(PendingSlot {
                                slot,
                                started: Some(out.started),
                            });
                            self.sending = None;
                        } else if out.offset == 0 && matches!(out.kind, SendKind::Sneak(_)) {
                            self.sneak.stalled = Some(out.started);
                            self.sending = None;
                        } else if out.offset == 0
                            && let SendKind::Movement(next) = out.kind
                        {
                            out.kind = SendKind::RecheckMovement(next);
                        }
                        return Ok(Step::Pending);
                    }
                    Some(0) => return Err(kestrel_protocol::Error::Io(ErrorKind::WriteZero).into()),
                    Some(n) if n <= remaining.len() => out.offset += n,
                    _ => return Err(Error::Order),
                }
            } else {
                if attempt_send(self.stream.flush())?.is_none() {
                    return Ok(Step::Pending);
                }
                if matches!(out.kind, SendKind::UseItem | SendKind::ReleaseItem) {
                    let kind = out.kind;
                    if matches!(kind, SendKind::UseItem)
                        && (self.withdrawn.is_some()
                            || now.duration_since(self.last_sample) >= SAMPLE)
                    {
                        self.movement_owed = true;
                    }
                    self.sending = None;
                    self.item_flushed(kind);
                    return Ok(Step::Progress);
                }
                if matches!(out.kind, SendKind::Primary) {
                    self.sending = None;
                    self.click = self.click.and_then(Click::after_flush);
                    self.last_was_movement = false;
                    // Give the peer a read before considering a follow-up.
                    return Ok(Step::Progress);
                }
                if let SendKind::Respawn = out.kind {
                    // A death can precede the first position. Once the player's
                    // deliberate request is flushed, its own reply timer applies.
                    self.waiting_position = None;
                    self.life = Life::Awaiting(now);
                }
                if let SendKind::Selection(slot) = out.kind {
                    self.session.selected(slot);
                    self.last_was_movement = false;
                }
                if let SendKind::Sneak(held) = out.kind {
                    self.sneak.flushed = held;
                    if !held {
                        self.sneak.must_stop = false;
                    }
                }
                if let SendKind::Movement(Motion {
                    pose: next,
                    look_only,
                }) = out.kind
                {
                    self.last_was_movement = true;
                    if !look_only {
                        self.movement_owed = false;
                    }
                    // A replacement inherits the write deadline, but position
                    // refresh was decided at its own sample time.
                    let refresh = !look_only
                        && self.last_sample.duration_since(self.last_position) >= REFRESH;
                    // A stalled frame can span multiple ticks. Drop elapsed
                    // samples instead of sending another step on this poll.
                    if !look_only && now.duration_since(self.last_sample) >= SAMPLE {
                        self.last_sample = now;
                    }
                    if self.session.pose().is_some_and(|old| old.feet != next.feet) || refresh {
                        self.last_position = now;
                    }
                    self.session.predicted(next);
                    if let Some(trial) = &mut self.trial {
                        trial.flushed(next);
                    }
                }
                // Every correction resets the incoming event count. A held
                // release still needs a turn after the mandatory reply.
                let release = matches!(out.kind, SendKind::Reply)
                    && (self.sneak.must_stop || self.item.releasing());
                self.sending = None;
                if release || self.sample_due() {
                    self.sample(now)?;
                }
            }
            return Ok(Step::Progress);
        }
        if self.unread.is_empty() {
            // Avoid continually reading past a boundary when an action has
            // already waited through a full event budget.
            let limit = if self.drain_actions && self.action_waiting() {
                self.session
                    .remaining_in_frame()
                    .unwrap_or(READ_SIZE)
                    .min(READ_SIZE)
            } else {
                READ_SIZE
            };
            match self.stream.read(&mut self.buffer[..limit]) {
                // An interrupted read says nothing about readiness. Retry on
                // the next poll before sampling ahead of corrections or EOF.
                Err(e) if e.kind() == ErrorKind::Interrupted => return Ok(Step::Pending),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if let Some(out) = &mut self.sending
                        && let SendKind::RecheckMovement(next) = out.kind
                    {
                        // No inbound bytes. Retry the exact sample without
                        // counting another movement tick or changing its age.
                        out.kind = SendKind::Movement(next);
                        return Ok(Step::Progress);
                    }
                    self.sample(now)?;
                    return Ok(if self.sending.is_some() {
                        Step::Progress
                    } else {
                        Step::Pending
                    });
                }
                Err(e) => return Err(kestrel_protocol::Error::from(e).into()),
                Ok(0) if self.session.partial_frame() => {
                    return Err(kestrel_protocol::Error::Io(ErrorKind::UnexpectedEof).into());
                }
                Ok(0) => return Ok(Step::Eof),
                Ok(n) if n <= limit => self.unread = 0..n,
                _ => return Err(Error::Order),
            }
        }
        // A fragmented update might invalidate this step. Withdraw before
        // decoding so no new pose can be mistaken for its starting point.
        self.withdraw_movement();
        let mut bytes = &self.buffer[self.unread.clone()];
        let event = self.session.ingest_at(scene, &mut bytes, received)?;
        self.unread.start = self.unread.end - bytes.len();
        let Some(event) = event else {
            return Ok(Step::Progress);
        };
        self.last_frame = now;
        match event {
            Event::Join(_) | Event::Respawn => {
                // Repeated respawns without a position share one deadline.
                self.waiting_position.get_or_insert(now);
            }
            Event::Correction => self.waiting_position = None,
            _ => {}
        }
        if self.pending_slot.is_some()
            && (matches!(event, Event::HeldItem | Event::Correction | Event::Respawn)
                || !self.can_act())
        {
            self.pending_slot = None;
        }
        if let Some(trial) = &mut self.trial {
            trial.observe(event, &self.session);
            if event == Event::Terrain && self.session.readiness() != crate::play::Readiness::Ready
            {
                trial.lost_support();
            }
        }
        // Keep the last pose available for rendering and focus recovery.
        // Only server Respawn reopens movement, even if a health update or
        // correction arrives before the server accepts the request.
        if event == Event::Vitals && self.session.vitals().is_some_and(|v| v.health <= 0.) {
            self.trial = None;
            if self.life.alive() {
                self.life = Life::Dead;
                self.controls.reset_held();
            }
        } else if matches!(event, Event::Riding | Event::Sleeping) {
            // Keep the death/respawn exchange independent. Only a real
            // exit from the last restriction starts the correction wait.
            if self.life.alive() {
                self.controls.focus(false);
                self.withdrawn = None;
                self.life = if self.session.suspended() {
                    Life::Suspended
                } else {
                    Life::Displaced(now)
                };
            }
        } else if event == Event::Impulse {
            // The trial can no longer attribute displacement to the player.
            // Repeated impulses and keepalives cannot extend this wait.
            self.trial = None;
            self.withdrawn = None;
            self.controls.reset_held();
            if self.life == Life::Active {
                self.life = Life::Displaced(now);
            }
        } else if event == Event::Respawn {
            self.life = Life::Active;
            self.controls.reset_held();
        } else if event == Event::Correction {
            if matches!(self.life, Life::Displaced(_)) {
                self.life = Life::Active;
            }
            // The peer's orientation supersedes unsampled local turns.
            self.controls.clear_look();
        }
        if matches!(
            event,
            Event::Join(_) | Event::Abilities | Event::GameMode | Event::Camera
        ) && self.life == Life::Active
            && !self.session.walking_permitted()
        {
            self.controls.focus(false);
            self.withdrawn = None;
        }
        if event == Event::Respawn || self.life == Life::Dead {
            self.sneak = Sneak::default();
        } else if self.sneak.held && !self.can_act() {
            self.release_sneak();
        }
        if self.click.is_some()
            && (!self.can_act()
                || matches!(
                    event,
                    Event::Correction
                        | Event::Respawn
                        | Event::HeldItem
                        | Event::Inventory
                        | Event::Camera
                        | Event::GameMode
                        | Event::Abilities
                ))
        {
            self.cancel_click();
        }
        self.observe_use(event);
        self.drain_actions &= self.action_waiting();
        if matches!(event, Event::Correction | Event::Respawn) {
            self.last_was_movement = false;
            self.movement_owed = false;
            self.last_position = now;
            self.last_sample = now;
            // A delayed correction acknowledgement must not immediately
            // trigger movement ahead of the next inbound update.
            self.incoming = 0;
        } else {
            self.incoming = self.incoming.saturating_add(1);
        }
        if event != Event::Disconnect {
            // Only the trusted pump announces the fixed development profile.
            // A connection accepts exactly one Join, before any correction.
            let reply = match event {
                Event::Join(_) => Some(self.session.client_settings()?),
                _ => self.session.take_reply(scene)?,
            };
            self.sending = reply.map(|bytes| Sending {
                kind: SendKind::Reply,
                bytes,
                offset: 0,
                started: now,
            });
            if self.sending.is_some() {
                self.withdrawn = None;
            }
            if self.sending.is_none() && self.sample_due() {
                self.sample(now)?;
            }
        }
        Ok(Step::Event(event))
    }
}

#[cfg(test)]
mod tests {
    mod item_fairness {
        include!("transport/item_fairness.rs");
    }
    mod item_tests {
        include!("transport/item_tests.rs");
    }
    mod item_order {
        include!("transport/item_order.rs");
    }
    mod item_motion {
        include!("transport/item_motion.rs");
    }
    mod primary_tests {
        include!("transport/primary_tests.rs");
    }
    use super::*;
    use kestrel_studio::capture::{FORMAT, Offscreen};
    use std::io::{self, Cursor};

    #[derive(Default)]
    struct SwingPeer {
        incoming: Cursor<Vec<u8>>,
        sent: Vec<u8>,
        next_write: Option<usize>,
        next_flush_error: Option<ErrorKind>,
        flushes: usize,
    }

    impl Read for SwingPeer {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.incoming.read(buf)? {
                0 => Err(ErrorKind::WouldBlock.into()),
                count => Ok(count),
            }
        }
    }

    impl Write for SwingPeer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            match self.next_write.take() {
                Some(0) => Err(ErrorKind::WouldBlock.into()),
                Some(n) => self.sent.write(&bytes[..n]),
                None => self.sent.write(bytes),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            if let Some(error) = self.next_flush_error.take() {
                return Err(error.into());
            }
            self.flushes += 1;
            Ok(())
        }
    }

    struct Peer {
        incoming: Cursor<Vec<u8>>,
        interrupt_eof: bool,
        sent: Vec<u8>,
        flushes: usize,
    }

    impl Read for Peer {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let count = self.incoming.read(buf)?;
            if count == 0 && std::mem::take(&mut self.interrupt_eof) {
                return Err(ErrorKind::Interrupted.into());
            }
            Ok(count)
        }
    }

    impl Write for Peer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.sent.write(&buf[..buf.len().min(20)])
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            if self.flushes == 2 {
                return Err(ErrorKind::Interrupted.into());
            }
            Ok(())
        }
    }

    fn positioned() -> Peer {
        // Join, one full column with a support block at (0, 0, 0), then a correction.
        let mut incoming = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".to_vec();
        incoming.extend([0x8d, 0x62, 0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        incoming.push(16);
        incoming.resize(incoming.len() + 12_288 + 256 - 1, 0);
        incoming.extend([34, 8]);
        for coordinate in [0.5_f64, 1.0, 0.5] {
            incoming.extend(coordinate.to_be_bytes());
        }
        incoming.extend([0; 9]);
        Peer {
            incoming: Cursor::new(incoming),
            interrupt_eof: true,
            sent: Vec::new(),
            flushes: 0,
        }
    }

    fn correction<'a>(scene: &mut Scene, peer: &'a mut Peer, now: Instant) -> Pump<&'a mut Peer> {
        let mut pump = Pump::start(scene, peer, Default::default(), now);
        assert!(matches!(
            pump.poll(scene, now),
            Ok(Step::Event(Event::Join(_)))
        ));
        // Finish the settings frame before testing correction writes.
        assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
        assert_eq!(pump.poll(scene, now), Ok(Step::Progress));
        let peer = &mut pump.live.as_mut().unwrap().stream;
        assert_eq!(
            std::mem::take(&mut peer.sent),
            b"\x0b\x15\x05en_US\x06\x02\x00\x00"
        );
        assert_eq!(peer.flushes, 1);
        assert_eq!(pump.poll(scene, now), Ok(Step::Event(Event::Terrain)));
        assert_eq!(pump.poll(scene, now), Ok(Step::Event(Event::Correction)));
        pump
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_interrupted_read_cannot_send_a_step_ahead_of_eof() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let now = Instant::now();
        let mut peer = positioned();
        let mut pump = correction(&mut scene, &mut peer, now);
        // Two writes, an interrupted flush and a successful retry.
        for expected in [
            Step::Progress,
            Step::Progress,
            Step::Pending,
            Step::Progress,
        ] {
            assert_eq!(pump.poll(&mut scene, now), Ok(expected));
        }
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
        assert_eq!(pump.poll(&mut scene, now + SAMPLE), Ok(Step::Pending));
        assert_eq!(pump.poll(&mut scene, now + SAMPLE), Ok(Step::Eof));
        assert_eq!(pump.poll(&mut scene, now + SAMPLE), Err(Error::Closed));
        // The only subsequent bytes are the correction acknowledgement.
        let incoming = peer.incoming.into_inner();
        let mut expected = incoming[incoming.len() - 35..].to_vec();
        expected[1] = 6;
        assert_eq!(peer.sent, expected);
        assert_eq!(peer.flushes, 3);
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_cancel_mid_write_or_timeout_during_flush_retires_the_stream() {
        let gpu = Offscreen::rgba8(true).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
        let now = Instant::now();
        let deadline = now + WRITE_LIMIT;
        for cancel in [true, false] {
            let mut peer = positioned();
            let mut pump = correction(&mut scene, &mut peer, now);
            let epoch = scene.epoch();
            assert_eq!(pump.poll(&mut scene, now), Ok(Step::Progress));
            if cancel {
                pump.close(&mut scene).unwrap();
            } else {
                let last = deadline - Duration::from_millis(1);
                assert_eq!(pump.poll(&mut scene, last), Ok(Step::Progress));
                assert_eq!(pump.poll(&mut scene, last), Ok(Step::Pending));
                assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Timeout));
            }
            assert!(!scene.is_current(&epoch));
            assert_eq!(pump.poll(&mut scene, deadline), Err(Error::Closed));
            assert_eq!(
                (peer.sent.len(), peer.flushes),
                if cancel { (20, 1) } else { (35, 2) }
            );
        }
    }
}
