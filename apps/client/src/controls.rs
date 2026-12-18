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

impl Intent {
    /// Scale one normalized movement sample while preserving the full turn.
    pub(crate) fn sneaking(mut self) -> Self {
        self.forward *= 0.30;
        self.right *= 0.30;
        self
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step;
    use kestrel_protocol::pose::Pose;

    #[test]
    fn sneak_scales_the_whole_diagonal_without_damping_the_turn() {
        let mut controls = Controls::default();
        controls.focus(true);
        controls.key(Key::Forward, true);
        controls.key(Key::Right, true);
        controls.look(37., -12.);
        let base = Pose {
            feet: [0., 4., 0.],
            yaw: -37.,
            pitch: 5.,
        };
        let intent = controls.sample().unwrap();
        let next = step::candidate(base, intent.sneaking()).unwrap();
        assert_eq!((next.yaw, next.pitch), (0., -7.));
        let [x, y, z] = next.feet;
        assert_eq!(y, base.feet[1]);
        assert!((x + 0.03 * FRAC_1_SQRT_2).abs() < 1e-12);
        assert!((z - 0.03 * FRAC_1_SQRT_2).abs() < 1e-12);
        assert!((x.hypot(z) - 0.03).abs() < 1e-12);

        // Releasing sneak must restore full speed with the same held keys.
        let walk = step::candidate(next, controls.sample().unwrap()).unwrap();
        assert!(((walk.feet[0] - x).hypot(walk.feet[2] - z) - 0.10).abs() < 1e-12);
    }

    #[test]
    fn sneak_preserves_small_steps_in_large_signed_coordinates_on_the_wire() {
        for (key, sign) in [(Key::Forward, 1.), (Key::Backward, -1.)] {
            let mut controls = Controls::default();
            controls.focus(true);
            controls.key(key, true);
            let base = Pose {
                feet: [0.5, 4., sign * 29_999_999.64],
                yaw: 0.,
                pitch: 0.,
            };
            let next = step::candidate(base, controls.sample().unwrap().sneaking()).unwrap();
            let expected = base.feet[2] + sign * 0.03;
            assert_eq!(next.feet, [0.5, 4., expected]);
            let body = step::packet(base, next, false).body().unwrap();
            assert_eq!(body[0], 0x04);
            assert_eq!(body[17..25], expected.to_be_bytes());
        }
    }
}
