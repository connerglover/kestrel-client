//! Opt-in observations of one uninterrupted forward trial or its idle reconnect.
//! No account, entity ID, raw input history, timestamps, file or network output.
use crate::{controls::Key, play::Event, transport::Input};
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

#[derive(Default)]
pub(crate) struct Trial {
    join: Option<(i32, u8)>,
    report: Option<Report>,
    phase: Phase,
    idle_queued: bool,
    observed_idle: bool,
}

impl Trial {
    pub(crate) fn event(&mut self, event: Event, pose: Option<Pose>) {
        match event {
            Event::Join(join) => self.join = Some((join.dimension, join.game_mode)),
            Event::Correction => {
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
            Event::Respawn => self.phase = Phase::Invalid,
            _ => {}
        }
    }

    pub(crate) fn input(&mut self, input: &Input) {
        match input {
            Input::Focus(false) if matches!(self.phase, Phase::Held | Phase::Released) => {
                self.phase = Phase::Invalid;
            }
            Input::Focus(_) | Input::Look(0., 0.) => {}
            Input::Key(Key::Forward, true)
                if self.phase == Phase::Idle && self.report.is_some() =>
            {
                // A pre-press idle frame could still be in flight.
                self.idle_queued = false;
                self.phase = Phase::Held;
            }
            Input::Key(Key::Forward, false) if self.phase == Phase::Held => {
                self.phase = Phase::Released;
            }
            // A second press, other directions or look changes would no
            // longer describe the single straight lane in the manifest.
            _ => self.phase = Phase::Invalid,
        }
    }

    pub(crate) fn sample(&mut self, forward: f64) {
        if self.phase == Phase::Held
            && forward == 1.0
            && let Some(report) = &mut self.report
        {
            report.held_ticks = report.held_ticks.saturating_add(1);
        }
        self.idle_queued = matches!(self.phase, Phase::Idle | Phase::Released) && forward == 0.0;
    }

    pub(crate) fn flushed(&mut self, next: Pose) {
        if let Some(report) = &mut self.report {
            if next.feet != report.final_feet {
                report.steps = report.steps.saturating_add(1);
                report.final_feet = next.feet;
            } else if self.idle_queued {
                self.observed_idle = true;
                if self.phase == Phase::Released {
                    report.released = true;
                    self.phase = Phase::Settled;
                }
            }
            self.idle_queued = false;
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
