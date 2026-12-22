//! Radian lookup with a 16-bit phase. Numeric reference in the supplied
//! net/minecraft/util/math/MathHelper.java, lines 8, 14–20 and 409.
//! The first lookup builds 256 KiB of samples using the native f64 sine.
//! Native math libraries can differ in the last bits. No cross-runtime
//! bit-for-bit comparison has been made.

use std::f64::consts::TAU;
use std::sync::LazyLock;

const STEPS: usize = 1 << 16;
const SCALE: f32 = (STEPS as f64 / TAU) as f32;
const QUARTER: f32 = (STEPS / 4) as f32;

static SAMPLES: LazyLock<Box<[f32]>> = LazyLock::new(|| {
    let step = TAU / STEPS as f64;
    (0..STEPS)
        .map(|index| (index as f64 * step).sin() as f32)
        .collect()
});

fn sample(phase: f32) -> f32 {
    // Truncate toward zero, saturating at signed limits (NaN becomes zero).
    // Narrowing only after that conversion wraps negative phases correctly.
    let index = phase as i32 as u16;
    SAMPLES[usize::from(index)]
}

/// Sine sampled at the truncated phase, without interpolation.
pub fn sin(radians: f32) -> f32 {
    sample(radians * SCALE)
}

/// Cosine offsets the floating-point phase before truncation. Moving this
/// offset to the integer index would change some negative-angle results.
pub fn cos(radians: f32) -> f32 {
    sample(radians * SCALE + QUARTER)
}

#[cfg(test)]
mod tests {
    use super::{cos, sin};
    use std::f32::consts::{FRAC_PI_2, TAU};

    #[test]
    fn cardinal_directions_and_turns() {
        for turn in [-TAU, 0.0, TAU] {
            assert_eq!(sin(turn), 0.0);
            assert_eq!(cos(turn), 1.0);
        }
        assert_eq!(sin(FRAC_PI_2), 1.0);
        assert_eq!(sin(-FRAC_PI_2), -1.0);
        assert_eq!(cos(-FRAC_PI_2), 0.0);
    }

    #[test]
    fn signed_fractional_indices_truncate_after_offset() {
        let half_step = TAU / 131_072.0;
        assert_eq!(sin(-half_step), 0.0);
        assert_eq!(sin(half_step), 0.0);
        assert_eq!(cos(-FRAC_PI_2 + half_step), 0.0);
        assert!((cos(-1.0) - 0.540_252_15).abs() < 1e-7);
        assert!((cos(1.0) - 0.540_332_85).abs() < 1e-7);
    }

    #[test]
    fn large_angles_keep_single_precision_phase_rounding() {
        assert!((sin(-10_000.125) - 0.421_304_8).abs() < 1e-7);
        assert!((cos(-10_000.125) + 0.906_919_1).abs() < 1e-7);
    }

    #[test]
    fn nonfinite_and_overflowing_phases_use_signed_conversion() {
        for lookup in [sin, cos] {
            assert_eq!(lookup(f32::NAN), 0.0);
            assert_eq!(lookup(f32::NEG_INFINITY), 0.0);
            assert_eq!(lookup(f32::MIN), 0.0);
            // i32::MAX wraps to the final sample, one step before a full turn.
            for radians in [f32::INFINITY, f32::MAX, 1_000_000.0] {
                assert!((lookup(radians) + 0.000_095_873_8).abs() < 1e-10);
            }
        }
    }
}
