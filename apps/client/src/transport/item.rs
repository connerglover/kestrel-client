//! One explicit use-in-air request per physical press. No inventory edits,
//! repeat timer, block placement or inferred outcome.
use super::{
    Error, Event, Life, Live, Pump, Read, Scene, SendKind, Sending, WRITE_LIMIT, Write,
    use_kind::{UseKind, classify},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct Press {
    pressed: Instant,
    kind: UseKind,
    revision: u64,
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
    pub(crate) fn secondary(
        &mut self,
        scene: &Scene,
        held: bool,
        now: Instant,
    ) -> Result<(), Error> {
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        live.session.check(scene)?;
        if !held {
            // Releasing a tap cannot withdraw a one-shot throw.
            if !live
                .item
                .pending()
                .is_some_and(|p| p.kind == UseKind::Instant)
            {
                live.stop_use();
            }
            return Ok(());
        }
        if let Some(trial) = &mut live.trial {
            trial.interaction();
        }
        if live.can_act()
            && matches!(live.item, Use::Idle | Use::Releasing { next: None, .. })
            && live.click.is_none()
            && live.pending_slot.is_none()
            && !live
                .sending
                .as_ref()
                .is_some_and(|s| matches!(s.kind, SendKind::Selection(_) | SendKind::Primary))
            && let Some(kind) = live.session.usable_item().and_then(classify)
        {
            live.withdraw_movement();
            let press = Press {
                pressed: now,
                kind,
                revision: live.session.held_revision(),
            };
            if let Use::Releasing { next, .. } = &mut live.item {
                // Preserve a single fresh edge behind its preceding release.
                *next = Some(press);
            } else {
                live.item = Use::Pending(press);
            }
        }
        Ok(())
    }
}

impl<T: Read + Write> Live<T> {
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
                || self.session.usable_item().is_none()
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
            Use::Pending(_)
                if self.unread.is_empty() && self.controls.pending_look() == (0., 0.) =>
            {
                (SendKind::UseItem, self.session.use_item_request()?, now)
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
