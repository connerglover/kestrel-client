use crate::controls::Intent;

/// Apply once to the normalized walking or sneaking sample during item use.
/// The factor is provisional pending a paired 1.8.9 movement trial.
pub(super) fn using_item(intent: Intent) -> Intent {
    Intent {
        forward: intent.forward * 0.20,
        right: intent.right * 0.20,
        ..intent
    }
}

#[cfg(test)]
mod tests {
    use super::using_item;
    use crate::{
        controls::{Controls, Key},
        step,
    };
    use kestrel_protocol::pose::Pose;

    #[test]
    fn diagonal_use_keeps_signed_turns_and_stacks_with_sneak() {
        for (forward, side, sign) in [
            (Key::Forward, Key::Left, 1.),
            (Key::Backward, Key::Right, -1.),
        ] {
            let mut controls = Controls::default();
            controls.focus(true);
            controls.key(forward, true);
            controls.key(side, true);
            let base = Pose {
                feet: [0., 4., 0.],
                yaw: -sign * 35.,
                pitch: 0.,
            };
            controls.look(sign * 35., -sign * 12.);
            let intent = controls.sample().unwrap();
            for (movement, length) in [
                (using_item(intent), 0.020),
                (using_item(intent.sneaking()), 0.006),
                (using_item(intent).sneaking(), 0.006),
            ] {
                let pose = step::candidate(base, movement).unwrap();
                assert_eq!((pose.yaw, pose.pitch), (0., -sign * 12.));
                let [x, y, z] = pose.feet;
                assert_eq!(y, 4.);
                assert_eq!(x, z);
                assert_eq!(x.signum(), f64::from(sign));
                assert!((x.hypot(z) - length).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn stationary_use_keeps_the_entire_look_sample() {
        let mut controls = Controls::default();
        controls.focus(true);
        controls.look(-146., 54.);
        let intent = controls.sample().unwrap();
        assert_eq!(using_item(intent), intent);
    }
}
