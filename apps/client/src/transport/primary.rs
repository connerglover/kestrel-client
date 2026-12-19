//! One physical edge owns at most one swing and one pinned follow-up.
use super::{Error, Live, Pump, Read, Scene, SendKind, Sending, Write};
use crate::play::PrimaryTarget;
use kestrel_scene::gpu::Camera;
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_millis(250);

#[derive(Clone, Copy)]
enum Phase {
    Swing(Option<PrimaryTarget>),
    Attack(PrimaryTarget),
}

#[derive(Clone, Copy)]
pub(super) struct Click {
    pressed: Instant,
    phase: Phase,
}

impl Click {
    pub(super) fn attacking(self) -> bool {
        matches!(self.phase, Phase::Attack(_))
    }

    pub(super) fn after_flush(self) -> Option<Self> {
        let Phase::Swing(Some(target)) = self.phase else {
            return None;
        };
        Some(Self {
            phase: Phase::Attack(target),
            ..self
        })
    }
}

impl<T: Read + Write> Pump<T> {
    pub(crate) fn primary(
        &mut self,
        scene: &Scene,
        camera: Camera,
        now: Instant,
    ) -> Result<(), Error> {
        let displayed = self.display_pose(scene)?;
        let live = self.live.as_mut().ok_or(Error::Closed)?;
        if let Some(trial) = &mut live.trial {
            trial.interaction();
        }
        live.expire_click(now);
        if !live.can_act()
            || !matches!(live.item, super::Use::Idle)
            || live.click.is_some()
            || live.pending_slot.is_some()
            || live.sneak.must_stop
            || live.sneak.held != live.sneak.flushed
            || live.sending.as_ref().is_some_and(|out| {
                matches!(
                    out.kind,
                    SendKind::Primary | SendKind::Selection(_) | SendKind::Sneak(_)
                )
            })
        {
            return Ok(());
        }
        let target = displayed.and_then(|pose| live.session.displayed_target(camera, pose));
        live.click = Some(Click {
            pressed: now,
            phase: Phase::Swing(target),
        });
        Ok(())
    }
}

impl<T: Read + Write> Live<T> {
    pub(super) fn cancel_click(&mut self) {
        self.click = None;
        // A prefix already accepted by the protected stream must be
        // completed, even when the remaining intent has been discarded.
        if self
            .sending
            .as_ref()
            .is_some_and(|out| matches!(out.kind, SendKind::Primary) && out.offset == 0)
        {
            self.sending = None;
        }
    }

    pub(super) fn expire_click(&mut self, now: Instant) {
        if self
            .click
            .is_some_and(|c| now.saturating_duration_since(c.pressed) >= FRESH)
        {
            self.cancel_click();
        }
    }

    pub(super) fn sample_click(&mut self, now: Instant) -> Result<bool, Error> {
        let Some(click) = self.click else {
            return Ok(false);
        };
        if !self.can_act() {
            self.cancel_click();
            return Ok(false);
        }
        let bytes = match click.phase {
            Phase::Swing(_) => self.session.swing_request()?,
            Phase::Attack(target) => {
                // Wait for a displayed turn. Never recompute the ray on
                // retry, even if another actor occupies the same pixels.
                if self.controls.pending_look() != (0., 0.) {
                    return Ok(false);
                }
                if !self.session.primary_valid(target) {
                    self.cancel_click();
                    return Ok(false);
                }
                self.session.attack_request(target)?
            }
        };
        self.sending = Some(Sending {
            kind: SendKind::Primary,
            bytes,
            offset: 0,
            started: now,
        });
        self.incoming = 0;
        self.drain_actions = false;
        Ok(true)
    }
}
