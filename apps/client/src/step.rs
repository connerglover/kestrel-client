use crate::controls::Intent;
use kestrel_protocol::{outbound::Outbound, pose::Pose};

const POSITION_LIMIT: f64 = 32_000_000.0;
const STEP: f64 = 0.10;

fn valid_feet(feet: [f64; 3]) -> bool {
    feet.into_iter()
        .all(|coordinate| (-POSITION_LIMIT..=POSITION_LIMIT).contains(&coordinate))
}

/// The camera and the next outgoing sample must agree on pitch saturation.
pub(crate) fn turn(base: Pose, yaw: f32, pitch: f32) -> Pose {
    Pose {
        yaw: base.yaw + yaw,
        pitch: (base.pitch + pitch).clamp(-90.0, 90.0),
        ..base
    }
}

/// Convert one 50 ms input sample into a horizontal pose proposal.
/// The caller determines whether the proposed step has flat support.
pub(crate) fn candidate(base: Pose, intent: Intent) -> Option<Pose> {
    if !valid_feet(base.feet)
        || !(-90.0..=90.0).contains(&base.pitch)
        || !(-1.0..=1.0).contains(&intent.forward)
        || !(-1.0..=1.0).contains(&intent.right)
        || !intent.pitch.is_finite()
    {
        return None;
    }

    let Pose { yaw, pitch, .. } = turn(base, intent.yaw, intent.pitch);
    if !yaw.is_finite() {
        return None;
    }
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let scale = STEP / intent.forward.hypot(intent.right).max(1.0);
    let [x, y, z] = base.feet;
    let feet = [
        x - scale * (sin * intent.forward + cos * intent.right),
        y,
        z + scale * (cos * intent.forward - sin * intent.right),
    ];
    valid_feet(feet).then_some(Pose { feet, yaw, pitch })
}

/// Choose the packet for a pose already checked for flat support.
pub(crate) fn packet(from: Pose, to: Pose, refresh: bool) -> Outbound {
    let position_changed = from.feet != to.feet || refresh;
    let look_changed = from.yaw != to.yaw || from.pitch != to.pitch;
    match (position_changed, look_changed) {
        (false, false) => Outbound::Ground(true),
        (true, false) => Outbound::Position {
            feet: to.feet,
            on_ground: true,
        },
        (false, true) => Outbound::Look {
            yaw: to.yaw,
            pitch: to.pitch,
            on_ground: true,
        },
        (true, true) => Outbound::PositionLook {
            pose: to,
            on_ground: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Pose = Pose {
        feet: [0.0, 4.0, 0.0],
        yaw: 0.0,
        pitch: 0.0,
    };
    const IDLE: Intent = Intent {
        forward: 0.0,
        right: 0.0,
        yaw: 0.0,
        pitch: 0.0,
    };

    #[test]
    fn rotates_forward_and_right_using_the_updated_yaw() {
        let forward = candidate(
            BASE,
            Intent {
                forward: 1.0,
                ..IDLE
            },
        )
        .unwrap();
        assert_eq!(forward.feet, [0.0, 4.0, 0.10]);
        let right = candidate(BASE, Intent { right: 1.0, ..IDLE }).unwrap();
        assert_eq!(right.feet, [-0.10, 4.0, 0.0]);

        let turn = candidate(
            BASE,
            Intent {
                forward: 1.0,
                yaw: 90.0,
                ..IDLE
            },
        )
        .unwrap();
        assert_eq!(turn.yaw, 90.0);
        assert!((turn.feet[0] + 0.10).abs() < 1e-12);
        assert_eq!(turn.feet[1], BASE.feet[1]);
        assert!(turn.feet[2].abs() < 1e-12);
    }

    #[test]
    fn normalizes_diagonals_and_clamps_relative_pitch() {
        let base = Pose {
            pitch: 60.0,
            ..BASE
        };
        let diagonal = candidate(
            base,
            Intent {
                forward: 1.0,
                right: 1.0,
                pitch: 40.0,
                ..IDLE
            },
        )
        .unwrap();
        assert!(diagonal.feet[0] < 0.0);
        assert!(diagonal.feet[2] > 0.0);
        assert!((diagonal.feet[0].hypot(diagonal.feet[2]) - STEP).abs() < 1e-12);
        assert_eq!(diagonal.pitch, 90.0);
        assert_eq!(
            candidate(
                diagonal,
                Intent {
                    pitch: -200.0,
                    ..IDLE
                }
            )
            .unwrap()
            .pitch,
            -90.0
        );
    }

    #[test]
    fn rejects_invalid_inputs_and_bounds() {
        for intent in [
            Intent {
                forward: f64::NAN,
                ..IDLE
            },
            Intent {
                right: -1.01,
                ..IDLE
            },
            Intent {
                yaw: f32::INFINITY,
                ..IDLE
            },
            Intent {
                pitch: f32::NEG_INFINITY,
                ..IDLE
            },
        ] {
            assert!(candidate(BASE, intent).is_none());
        }

        let edge = Pose {
            feet: [-POSITION_LIMIT, 4.0, 0.0],
            ..BASE
        };
        assert!(candidate(edge, IDLE).is_some());
        assert!(candidate(edge, Intent { right: 1.0, ..IDLE }).is_none());
        let invalid_base = Pose {
            feet: [0.0, f64::INFINITY, 0.0],
            ..BASE
        };
        assert!(candidate(invalid_base, IDLE).is_none());
        let large_yaw = Pose {
            yaw: f32::MAX,
            ..BASE
        };
        assert!(
            candidate(
                large_yaw,
                Intent {
                    yaw: f32::MAX,
                    ..IDLE
                }
            )
            .is_none()
        );
    }

    #[test]
    fn sends_only_required_fields_and_refreshes_position() {
        let look = Pose {
            pitch: 30.0,
            ..BASE
        };
        let moved = Pose {
            feet: [0.0, 4.0, 0.10],
            ..BASE
        };
        let moved_and_looked = Pose {
            feet: moved.feet,
            ..look
        };

        assert_eq!(packet(BASE, BASE, false), Outbound::Ground(true));
        for (pose, refresh) in [(moved, false), (BASE, true)] {
            assert_eq!(
                packet(BASE, pose, refresh),
                Outbound::Position {
                    feet: pose.feet,
                    on_ground: true
                }
            );
        }
        assert_eq!(
            packet(BASE, look, false),
            Outbound::Look {
                yaw: look.yaw,
                pitch: look.pitch,
                on_ground: true
            }
        );
        for (pose, refresh) in [(moved_and_looked, false), (look, true)] {
            assert_eq!(
                packet(BASE, pose, refresh),
                Outbound::PositionLook {
                    pose,
                    on_ground: true
                }
            );
        }
    }
}
