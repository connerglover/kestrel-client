//! Tracks ordinary movement intent from the focused, trusted host.

use std::f64::consts::FRAC_1_SQRT_2;

const MAX_YAW_DELTA: f32 = 360.0;
const MAX_PITCH_DELTA: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Forward,
    Backward,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intent {
    pub forward: f64,
    pub right: f64,
    pub yaw: f32,
    pub pitch: f32,
}

/// A fresh instance ignores input until the host grants focus.
#[derive(Default)]
pub struct Controls {
    focused: bool,
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    yaw: f32,
    pitch: f32,
}

impl Controls {
    pub(crate) fn reset_held(&mut self) {
        *self = Self {
            focused: self.focused,
            ..Self::default()
        };
    }

    pub fn focus(&mut self, focused: bool) {
        if focused {
            self.focused = true;
        } else {
            *self = Self::default();
        }
    }

    pub fn key(&mut self, key: Key, held: bool) {
        if !self.focused {
            return;
        }
        *match key {
            Key::Forward => &mut self.forward,
            Key::Backward => &mut self.backward,
            Key::Left => &mut self.left,
            Key::Right => &mut self.right,
        } = held;
    }

    /// Accumulate a finite pair of relative angles in degrees. Each pending
    /// axis saturates independently at its limit until the next sample.
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        if self.focused && yaw.is_finite() && pitch.is_finite() {
            self.yaw = (self.yaw + yaw).clamp(-MAX_YAW_DELTA, MAX_YAW_DELTA);
            self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH_DELTA, MAX_PITCH_DELTA);
        }
    }

    /// Return held movement and drain the pending look deltas.
    pub fn sample(&mut self) -> Option<Intent> {
        let intent = self.intent()?;
        self.clear_look();
        Some(intent)
    }

    pub(crate) fn pending_look(&self) -> (f32, f32) {
        (self.yaw, self.pitch)
    }

    pub(crate) fn clear_look(&mut self) {
        self.yaw = 0.0;
        self.pitch = 0.0;
    }

    pub(crate) fn intent(&self) -> Option<Intent> {
        if !self.focused {
            return None;
        }
        let mut forward = f64::from(self.forward) - f64::from(self.backward);
        let mut right = f64::from(self.right) - f64::from(self.left);
        if forward != 0.0 && right != 0.0 {
            forward *= FRAC_1_SQRT_2;
            right *= FRAC_1_SQRT_2;
        }
        Some(Intent {
            forward,
            right,
            yaw: self.yaw,
            pitch: self.pitch,
        })
    }
}
