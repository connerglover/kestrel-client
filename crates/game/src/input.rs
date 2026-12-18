//! Logical movement intent from a single focused input snapshot.
//!
//! Behavioral references in the owner-supplied 1.8.9 tree:
//! net/minecraft/client/input/KeyboardInput.java (tick) and
//! net/minecraft/entity/LivingEntity.java (lines 1478–1479).
//! Key binding, focus, item use, sprint eligibility and physics live outside
//! this conversion. In particular, apply living-entity damping later.

#[derive(Debug, Default, Copy, Clone)]
pub struct Keys {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

/// Return [strafe, forward] with positive left and forward. Opposites cancel
/// independently and diagonal input retains the full value of each axis.
pub fn axes(keys: Keys) -> [f32; 2] {
    let magnitude = if keys.sneak { 0.3 } else { 1.0 };
    let axis = |positive: bool, negative: bool| {
        f32::from(i8::from(positive) - i8::from(negative)) * magnitude
    };
    [axis(keys.left, keys.right), axis(keys.forward, keys.back)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposing_keys_cancel_only_their_own_axis() {
        let mut keys = Keys::default();
        assert_eq!(axes(keys), [0.0, 0.0]);
        keys.left = true;
        keys.forward = true;
        assert_eq!(axes(keys), [1.0, 1.0]);
        keys.back = true;
        assert_eq!(axes(keys), [1.0, 0.0]);
        keys.right = true;
        assert_eq!(axes(keys), [0.0, 0.0]);
        keys.forward = false;
        assert_eq!(axes(keys), [0.0, -1.0]);
        keys.left = false;
        assert_eq!(axes(keys), [-1.0, -1.0]);
    }

    #[test]
    fn only_sneak_scales_the_input_before_motion() {
        for jump in [false, true] {
            for sprint in [false, true] {
                let mut keys = Keys {
                    forward: true,
                    right: true,
                    jump,
                    sprint,
                    ..Keys::default()
                };
                assert_eq!(axes(keys), [-1.0, 1.0]);
                keys.sneak = true;
                assert_eq!(axes(keys), [-0.3, 0.3]);
            }
        }
    }
}
