//! Relative mouse motion for one focused frame, with smoothing disabled.
//!
//! References in the supplied 1.8.9 tree under net/minecraft:
//! client/MouseInput.java (updateMouse), client/render/GameRenderer.java
//! 938–960, entity/Entity.java 250–258 and client/option/GameOptions.java
//! 71, 551–558. The caller handles input collection, focus and any previous
//! angles used for interpolation. This function never accesses a device.

/// Apply right-positive and up-positive counts to angles in degrees.
/// Yaw stays unwrapped. Pitch is positive down and limited to ±90 degrees.
/// Kestrel ignores samples outside the sensitivity slider range (0..=1,
/// default 0.5) or with nonfinite starting angles.
pub fn turn(yaw: &mut f32, pitch: &mut f32, dx: i32, dy: i32, sensitivity: f32, invert: bool) {
    if !(0.0..=1.0).contains(&sensitivity) || !yaw.is_finite() || !pitch.is_finite() {
        return;
    }

    // Preserve single precision through count scaling, then accumulate the
    // angular change in double precision before rounding each stored angle.
    let base = sensitivity * 0.6 + 0.2;
    let gain = base * base * base * 8.0;
    let degrees = |counts: i32| f64::from(counts as f32 * gain) * 0.15;
    let vertical = degrees(dy);
    *yaw = (f64::from(*yaw) + degrees(dx)) as f32;
    let next = f64::from(*pitch) + if invert { vertical } else { -vertical };
    *pitch = (next as f32).clamp(-90.0, 90.0);
}

#[cfg(test)]
mod tests {
    use super::turn;

    #[test]
    fn inversion_changes_only_pitch_and_yaw_crosses_a_full_turn() {
        for (invert, expected_pitch) in [(false, 2.0), (true, 8.0)] {
            let (mut yaw, mut pitch) = (359.0, 5.0);
            turn(&mut yaw, &mut pitch, 10, 20, 0.5, invert);
            assert_eq!((yaw, pitch), (360.5, expected_pitch));
        }
    }

    #[test]
    fn gain_matches_slider_endpoints_and_interior_rounding() {
        for (sensitivity, dx, expected_bits) in [
            (0.0, 10, 0x3dc4_9ba7),   // about 0.096 degrees
            (0.35, -17, 0xbfb3_f76e), // about -1.405988 degrees
            (1.0, 10, 0x40c4_9ba7),   // about 6.144 degrees
        ] {
            let (mut yaw, mut pitch) = (0.0, 0.0);
            turn(&mut yaw, &mut pitch, dx, 0, sensitivity, false);
            assert_eq!(yaw.to_bits(), expected_bits);
            assert_eq!(pitch, 0.0);
        }
    }

    #[test]
    fn large_counts_stop_at_both_poles_without_sticking() {
        let (mut yaw, mut pitch) = (0.0, 0.0);
        turn(&mut yaw, &mut pitch, 0, i32::MIN, 1.0, true);
        assert_eq!(pitch, -90.0);
        turn(&mut yaw, &mut pitch, 0, i32::MAX, 1.0, true);
        assert_eq!(pitch, 90.0);
        turn(&mut yaw, &mut pitch, 0, 10, 0.5, false);
        assert_eq!(pitch, 88.5);
    }

    #[test]
    fn invalid_sensitivity_cannot_corrupt_either_angle() {
        let (mut yaw, mut pitch) = (15.0, -10.0);
        for bad in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
            turn(&mut yaw, &mut pitch, 20, -30, bad, false);
            assert_eq!((yaw, pitch), (15.0, -10.0));
        }
    }
}
