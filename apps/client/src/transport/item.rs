//! One explicit use request per physical press. Nothing is placed, consumed
//! or changed locally. The server owns the outcome.
use super::{
    Error, Event, Life, Live, Pump, Read, Scene, SendKind, Sending, WRITE_LIMIT, Write,
    use_kind::{UseKind, classify},
};
use crate::play::UseTarget;
use kestrel_scene::gpu::Camera;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct Press {
    pressed: Instant,
    kind: UseKind,
    revision: u64,
    // Only transport-only air fixtures lack a submitted frame.
    target: Option<UseTarget>,
}

#[derive(Default, Clone, Copy)]
pub(super) enum Use {
    #[default]
    Idle,
    Pending(Press),
    Held {
        revision: u64,
    },
    // A start has reached the stream. Preserve the release deadline even
    // across zero-byte stalls and compression changes.
    Releasing {
        since: Option<Instant>,
        next: Option<Press>,
    },
}

impl Use {
    pub(super) fn aimed(self) -> bool {
        self.pending().is_some_and(|press| press.target.is_some())
    }
    pub(super) fn waiting(self) -> bool {
        matches!(self, Self::Pending(_) | Self::Releasing { .. })
    }

    pub(super) fn releasing(self) -> bool {
        matches!(self, Self::Releasing { .. })
    }

    pub(super) fn timed_out(self, now: Instant) -> bool {
        matches!(self, Self::Releasing { since: Some(t), .. } if now.duration_since(t) >= WRITE_LIMIT)
    }

    fn pending(self) -> Option<Press> {
        match self {
            Self::Pending(press) => Some(press),
            Self::Releasing { next, .. } => next,
            _ => None,
        }
    }

    fn revision(self) -> Option<u64> {
        match self {
            Self::Held { revision } => Some(revision),
            _ => self.pending().map(|p| p.revision),
        }
    }
}

impl<T: Read + Write> Pump<T> {
    pub(crate) fn use_at(
        &mut self,
        scene: &Scene,
        camera: Camera,
        now: Instant,
    ) -> Result<(), Error> {
        let Some(pose) = self.display_pose(scene)? else {
            return Ok(());
        };
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        if let Some(trial) = &mut live.trial {
            trial.interaction();
        }
        if let Some(target) = live.session.secondary_aim(camera, pose) {
            live.start_use(Some(target), now);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn secondary(
        &mut self,
        scene: &Scene,
        held: bool,
        now: Instant,
    ) -> Result<(), Error> {
        if !held {
            return self.end_use(scene);
        }
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        if let Some(trial) = &mut live.trial {
            trial.interaction();
        }
        live.start_use(None, now);
        Ok(())
    }

    pub(crate) fn end_use(&mut self, scene: &Scene) -> Result<(), Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        if !live
            .item
            .pending()
            .is_some_and(|p| p.kind == UseKind::Instant)
        {
            live.stop_use();
        }
        Ok(())
    }
}

impl<T: Read + Write> Live<T> {
    fn start_use(&mut self, target: Option<UseTarget>, now: Instant) {
        let kind = if target.is_some_and(UseTarget::is_block) {
            // One request against the chosen face, even with an empty hand.
            UseKind::Instant
        } else if let Some(kind) = self.session.usable_item().and_then(classify) {
            kind
        } else {
            return;
        };
        if self.can_act()
            && matches!(self.item, Use::Idle | Use::Releasing { next: None, .. })
            && self.click.is_none()
            && self.pending_slot.is_none()
            && !self.sneak.must_stop
            && self.sneak.held == self.sneak.flushed
            && !self.sending.as_ref().is_some_and(|s| {
                matches!(
                    s.kind,
                    SendKind::Selection(_) | SendKind::Primary | SendKind::Sneak(_)
                )
            })
        {
            if !self.movement_owed {
                self.withdraw_movement();
            }
            let press = Press {
                pressed: now,
                kind,
                revision: self.session.held_revision(),
                target,
            };
            if let Use::Releasing { next, .. } = &mut self.item {
                // Preserve a single fresh edge behind its preceding release.
                *next = Some(press);
            } else {
                self.item = Use::Pending(press);
            }
        }
    }

    pub(super) fn stop_use(&mut self) {
        match self.item {
            Use::Idle => (),
            Use::Releasing { since, .. } => self.item = Use::Releasing { since, next: None },
            Use::Pending(Press { kind, .. }) => {
                if let Some(out) = &self.sending
                    && matches!(out.kind, SendKind::UseItem)
                {
                    if out.offset != 0 {
                        if kind == UseKind::Held {
                            self.item = Use::Releasing {
                                since: None,
                                next: None,
                            };
                        }
                        return;
                    }
                    self.sending = None;
                }
                self.item = Use::Idle;
            }
            Use::Held { .. } => {
                self.withdraw_movement();
                self.item = Use::Releasing {
                    since: None,
                    next: None,
                };
            }
        }
    }

    pub(super) fn cancel_unwritten_use(&mut self) {
        // Looking around after the first byte must never release a held
        // bow or sword, even while the rest of that frame is blocked.
        if self.item.pending().is_some()
            && (self.item.releasing()
                || !self
                    .sending
                    .as_ref()
                    .is_some_and(|s| matches!(s.kind, SendKind::UseItem) && s.offset != 0))
        {
            self.stop_use();
        }
    }

    pub(super) fn expire_use(&mut self, now: Instant) {
        if self
            .item
            .pending()
            .is_some_and(|p| now.saturating_duration_since(p.pressed) >= Duration::from_millis(250))
        {
            self.cancel_unwritten_use();
        }
    }

    pub(super) fn observe_use(&mut self, event: Event) {
        if event == Event::Respawn || self.life == Life::Dead {
            self.item = Use::Idle;
        } else if let Some(revision) = self.item.revision()
            && (!self.can_act()
                || self.session.held_revision() != revision
                || (!self.item.aimed() && self.session.usable_item().is_none())
                || (self.item.aimed() && matches!(event, Event::Terrain | Event::Object))
                || matches!(
                    event,
                    Event::Correction
                        | Event::HeldItem
                        | Event::Camera
                        | Event::GameMode
                        | Event::Abilities
                        | Event::Unsupported(0x2d..=0x30)
                ))
        {
            self.stop_use();
        }
    }

    pub(super) fn sample_use(&mut self, now: Instant) -> Result<bool, Error> {
        let (kind, bytes, started) = match self.item {
            Use::Releasing { since, next } => {
                let started = since.unwrap_or(now);
                self.item = Use::Releasing {
                    since: Some(started),
                    next,
                };
                (
                    SendKind::ReleaseItem,
                    self.session.release_item_request()?,
                    started,
                )
            }
            Use::Pending(press)
                if self.unread.is_empty() && self.controls.pending_look() == (0., 0.) =>
            {
                if press
                    .target
                    .is_some_and(|t| !self.session.secondary_valid(t))
                {
                    self.stop_use();
                    return Ok(false);
                }
                let bytes = match press.target {
                    Some(target) if target.is_block() => self.session.use_block_request(target)?,
                    _ => self.session.use_item_request()?,
                };
                (SendKind::UseItem, bytes, now)
            }
            _ => return Ok(false),
        };
        self.sending = Some(Sending {
            kind,
            bytes,
            offset: 0,
            started,
        });
        self.incoming = 0;
        self.drain_actions = false;
        Ok(true)
    }

    pub(super) fn item_flushed(&mut self, kind: SendKind) {
        self.item = match (kind, self.item) {
            (
                SendKind::UseItem,
                Use::Pending(Press {
                    kind: UseKind::Held,
                    revision,
                    ..
                }),
            ) => Use::Held { revision },
            (SendKind::UseItem, release @ Use::Releasing { .. }) => release,
            (
                SendKind::ReleaseItem,
                Use::Releasing {
                    next: Some(press), ..
                },
            ) => Use::Pending(press),
            _ => Use::Idle,
        };
        self.last_was_movement = false;
    }
}
