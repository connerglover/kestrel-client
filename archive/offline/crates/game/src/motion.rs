//! One dry-land movement tick, adapting the supplied 1.8.9 entity calculations.
//!
//! Source locations relative to net/minecraft/entity:
//! - Entity.java:922–937: normalize and rotate steering.
//! - LivingEntity.java:56,1121–1137,1148–1215,1478–1481: sprint modifier,
//!   jump, traction, gravity, damping and order of operations.
//! - player/PlayerEntity.java:113,135,458–470,1330–1332: default attributes.
//!
//! The caller handles the initial tiny-velocity cutoff, jump permission and
//! cooldown, collision, and all contact queries. Use loaded terrain and default
//! player attributes only. No fluids, climbing, flight, effects or custom speeds.

use crate::trig::{cos, sin};

fn retention(grounded: bool, slipperiness: f32) -> f32 {
    if grounded { 0.91 * slipperiness } else { 0.91 }
}

/// Add steering to XYZ velocity before moving. Supply [strafe, forward] after
/// sneaking, yaw in degrees and the positive slipperiness of the starting block.
/// On airborne ticks, use the sprint state sampled at the end of the last tick.
pub fn accelerate(
    velocity: &mut [f64; 3],
    axes: [f32; 2],
    yaw: f32,
    grounded: bool,
    sprinting: bool,
    slipperiness: f32,
) {
    let [side, forward] = axes.map(|axis| axis * 0.98);
    let squared = side * side + forward * forward;
    if squared < 0.0001 {
        return;
    }

    // Ground speed uses a widened float attribute and float sprint modifier.
    // Air control instead uses a double modifier before rounding back to f32.
    let speed = if grounded {
        let walk = f64::from(0.1_f32);
        let multiplier = if sprinting {
            1.0 + f64::from(0.3_f32)
        } else {
            1.0
        };
        let traction = retention(true, slipperiness);
        (walk * multiplier) as f32 * (0.162_771_36 / (traction * traction * traction))
    } else {
        let air = f64::from(0.02_f32);
        if sprinting {
            (air + air * 0.3) as f32
        } else {
            air as f32
        }
    };

    // Cap diagonal input without boosting a partial stick deflection.
    let magnitude = f64::from(squared).sqrt() as f32;
    let scale = speed / magnitude.max(1.0);
    let (side_axis, forward_axis) = (side * scale, forward * scale);
    let angle = yaw * std::f32::consts::PI / 180.0;
    let (s, c) = (sin(angle), cos(angle));
    velocity[0] += f64::from(side_axis * c - forward_axis * s);
    velocity[2] += f64::from(forward_axis * c + side_axis * s);
}

/// Apply an authorized jump before steering. Running adds a horizontal impulse.
pub fn jump(velocity: &mut [f64; 3], yaw: f32, sprinting: bool) {
    velocity[1] = f64::from(0.42_f32);
    if sprinting {
        // Unlike steering, jump rounds the conversion factor before multiplying.
        let angle = yaw * (std::f64::consts::PI / 180.0) as f32;
        velocity[0] -= f64::from(0.2 * sin(angle));
        velocity[2] += f64::from(0.2 * cos(angle));
    }
}

/// Update post-collision velocity using the contact state *before* the move.
pub fn drag(velocity: &mut [f64; 3], grounded: bool, slipperiness: f32) {
    let horizontal = f64::from(retention(grounded, slipperiness));
    velocity[0] *= horizontal;
    velocity[2] *= horizontal;
    velocity[1] = (velocity[1] - 0.08) * f64::from(0.98_f32);
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent numeric fixtures for the default player, not gameplay captures.
    #[test]
    fn steering_depends_on_ground_material_and_effective_sprint() {
        for (grounded, sprint, slip, expected) in [
            (true, false, 0.6, 0.09799998998641968),
            (true, true, 0.6, 0.1273999810218811),
            (true, false, 0.98, 0.02249062992632389),
            (false, false, 0.6, 0.019600000232458115),
            (false, true, 0.98, 0.0254799984395504),
        ] {
            let mut v = [0.0, -0.125, 0.0];
            accelerate(&mut v, [0.0, 1.0], 0.0, grounded, sprint, slip);
            assert_eq!(v, [0.0, -0.125, expected]);
        }
    }

    #[test]
    fn diagonal_limit_and_sneak_preserve_input_strength() {
        let mut v = [0.0; 3];
        accelerate(&mut v, [1.0, -1.0], 0.0, true, false, 0.6);
        let component = 0.0707106664776802;
        assert_eq!(v, [component, 0.0, -component]);
        let mut slow = [0.0; 3];
        accelerate(&mut slow, [0.01, 0.0], 0.0, true, false, 0.6);
        assert_eq!(slow, [0.0; 3]);
        accelerate(&mut slow, [0.3, 0.0], 0.0, true, false, 0.6);
        assert_eq!(slow, [0.029399998486042023, 0.0, 0.0]);
    }

    #[test]
    fn sprint_jump_and_steering_follow_yaw_without_resetting_momentum() {
        let mut v = [0.25, -0.5, 0.0];
        jump(&mut v, 90.0, true);
        accelerate(&mut v, [0.0, 1.0], 90.0, true, true, 0.6);
        assert_eq!(v[0], 0.25 - f64::from(0.2_f32) - 0.1273999810218811);
        assert_eq!(v[1], 0.41999998688697815);
        assert!(v[2].abs() < 1e-12);
    }

    #[test]
    fn drag_uses_starting_contact_and_applies_gravity_before_damping() {
        let mut v = [1.0, -0.5, -1.0];
        jump(&mut v, 0.0, false);
        drag(&mut v, true, 0.6);
        assert_eq!(
            v,
            [0.546000063419342, 0.33319999363422365, -0.546000063419342]
        );
        let mut air = [1.0, 0.0, -1.0];
        drag(&mut air, false, 0.98);
        let factor = f64::from(0.91_f32);
        assert_eq!(air, [factor, -0.0784000015258789, -factor]);
    }
}
