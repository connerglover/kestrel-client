//! Opt-in observations of one uninterrupted forward trial or its idle reconnect.
//! No account, entity ID, raw input history, timestamps, file or network output.
use crate::{
    controls::Key,
    play::{Event, Session},
    transport::Input,
};
use kestrel_protocol::pose::Pose;

#[cfg(test)]
mod tests;

/// Client evidence only. The final local pose cannot establish server acceptance.
#[derive(Debug, PartialEq)]
pub struct Report {
    pub dimension: i32,
    pub mode: u8,
    /// First position correction after Join Game, before trial input.
    pub spawn: Pose,
    /// Forward samples, independent of terrain clearance and transport progress.
    pub held_ticks: u32,
    /// Translated poses committed after a successful flush.
    pub steps: u32,
    /// Forward was released and a subsequent stationary sample flushed.
    pub released: bool,
    /// Corrections after the first, including before the first input.
    pub corrections: u32,
    pub final_feet: [f64; 3],
}

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Held,
    Released,
    Settled,
    Invalid,
}

enum Sample {
    Idle,
    Forward,
}

#[derive(Default)]
pub(crate) struct Trial {
    join: Option<(i32, u8)>,
    report: Option<Report>,
    phase: Phase,
    pending: Option<Sample>,
    observed_idle: bool,
}

impl Trial {
    /// Losing the floor or receiving a new pose invalidates the previous
    /// stationary flush. The transport reads these updates only between
    /// writes, so no in-flight movement can still complete here.
    pub(crate) fn lost_support(&mut self) {
        self.pending = None;
        self.observed_idle = false;
        if self.phase == Phase::Settled {
            self.phase = Phase::Released;
            if let Some(report) = &mut self.report {
                report.released = false;
            }
        }
    }

    /// Check each decoded event, even if the next buffered frame restores
    /// control before another movement sample. The manifest has one mode.
    pub(crate) fn observe(&mut self, event: Event, session: &Session) {
        self.event(event, session.pose());
        if matches!(
            event,
            Event::Join(_) | Event::Abilities | Event::GameMode | Event::Camera
        ) && (!session.walking_permitted()
            || session.game_mode() != self.join.map(|(_, mode)| mode))
        {
            self.phase = Phase::Invalid;
        }
    }

    fn event(&mut self, event: Event, pose: Option<Pose>) {
        match event {
            Event::Join(join) => self.join = Some((join.dimension, join.game_mode)),
            Event::Correction => {
                self.lost_support();
                let (Some((dimension, mode)), Some(pose)) = (self.join, pose) else {
                    self.phase = Phase::Invalid;
                    return;
                };
                if let Some(report) = &mut self.report {
                    report.corrections = report.corrections.saturating_add(1);
                    report.final_feet = pose.feet;
                } else {
                    self.report = Some(Report {
                        dimension,
                        mode,
                        spawn: pose,
                        held_ticks: 0,
                        steps: 0,
                        released: false,
                        corrections: 0,
                        final_feet: pose.feet,
                    });
                }
            }
            Event::Respawn | Event::Riding | Event::Sleeping => self.phase = Phase::Invalid,
            // Inventory and held-item updates from the server are not input.
            _ => {}
        }
    }

    /// Either attack or use ends the baseline at press time, even if no
    /// action reaches the server. The report never needs the button or target.
    pub(crate) fn interaction(&mut self) {
        self.phase = Phase::Invalid;
    }

    pub(crate) fn input(&mut self, input: &Input) {
        match input {
            Input::Focus(false) if matches!(self.phase, Phase::Held | Phase::Released) => {
                self.phase = Phase::Invalid;
            }
            // The pump retires the trial on death. Enter while alive is inert.
            Input::Focus(_)
            | Input::Look(0., 0.)
            | Input::ScrollSlot(0)
            | Input::RequestRespawn => {}
            Input::Key(Key::Forward, true)
                if self.phase == Phase::Idle && self.report.is_some() =>
            {
                self.phase = Phase::Held;
            }
            Input::Key(Key::Forward, false)
                if self.phase == Phase::Held
                    && self.report.as_ref().is_some_and(|r| r.held_ticks > 0) =>
            {
                self.phase = Phase::Released;
            }
            // The baseline cannot represent a sneak transition or hotbar
            // selection, even if the write never reaches the peer.
            Input::Sneak(_)
            | Input::SelectSlot(_)
            | Input::ScrollSlot(_)
            | Input::Key(..)
            | Input::Look(..) => self.phase = Phase::Invalid,
        }
    }

    pub(crate) fn sample(&mut self, forward: f64) {
        let Some(report) = &mut self.report else {
            return;
        };
        // A new sample replaces a proposal that lacked terrain support.
        // The transport cannot sample again while a write is in flight.
        self.pending = match (&self.phase, forward) {
            (Phase::Held, 1.0) => {
                report.held_ticks = report.held_ticks.saturating_add(1);
                Some(Sample::Forward)
            }
            (Phase::Idle | Phase::Released | Phase::Settled, 0.0) => Some(Sample::Idle),
            _ => {
                self.phase = Phase::Invalid;
                None
            }
        };
    }

    pub(crate) fn flushed(&mut self, next: Pose) {
        let Some(report) = &mut self.report else {
            self.phase = Phase::Invalid;
            return;
        };
        match (self.pending.take(), next.feet != report.final_feet) {
            (Some(Sample::Forward), true) => {
                report.steps = report.steps.saturating_add(1);
                report.final_feet = next.feet;
            }
            // A wall can stop movement. Even after release this flush
            // belongs to the held sample and cannot establish settlement.
            (Some(Sample::Forward), false) => {}
            (Some(Sample::Idle), false) => match self.phase {
                Phase::Idle => self.observed_idle = true,
                Phase::Released => {
                    report.released = true;
                    self.phase = Phase::Settled;
                }
                _ => {}
            },
            _ => self.phase = Phase::Invalid,
        }
    }

    pub(crate) fn finish(self) -> Option<Report> {
        match self.phase {
            Phase::Idle if self.observed_idle => self.report,
            Phase::Settled => self.report,
            _ => None,
        }
    }
}
