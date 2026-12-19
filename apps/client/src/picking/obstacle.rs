//! Visible moving geometry can cover the center of the view before terrain.

use super::{DEPTH_MARGIN, actor, box_entry};
use kestrel_scene::gpu::Actor;

pub(super) fn obstructed(
    eye: [f64; 3],
    ray: [f64; 3],
    limit: f64,
    mut actors: impl Iterator<Item = Actor>,
    mut obstacles: impl Iterator<Item = [i32; 3]>,
) -> bool {
    if !limit.is_finite()
        || limit < 0.
        || !eye.iter().all(|v| v.is_finite())
        || !(0.999_999..=1.000_001).contains(&ray.iter().map(|v| v * v).sum::<f64>())
    {
        return true;
    }

    let end = limit + DEPTH_MARGIN;
    actors.any(|instance| {
        // Every rotated part is within two blocks of the base on each axis.
        let base = instance.position.map(|v| f64::from(v) / 32.);
        (0..3).all(|i| (base[i] - eye[i]).abs() <= end + 2.)
            && actor::distance(instance, eye, ray).is_some_and(|t| t <= end)
    }) || obstacles.any(|position| {
        // vs_falling takes a fixed-point bottom center, not a cube center.
        let [x, y, z] = position.map(|v| f64::from(v) / 32.);
        let min = [x - 0.5, y, z - 0.5];
        box_entry(eye, ray, min, min.map(|v| v + 1.)).is_some_and(|t| t <= end)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::iter::empty;

    const FORWARD: [f64; 3] = [0., 0., -1.];

    #[test]
    fn actor_surface_blocks_a_tie_but_the_leg_gap_stays_open() {
        let pilot = Actor {
            position: [0, 0, -64],
            style: 0,
            yaw: 0,
            head_yaw: 0,
            pitch: 0,
        };
        let blocked = |height, limit| {
            obstructed(
                [0., height, 0.],
                FORWARD,
                limit,
                [pilot].into_iter(),
                empty(),
            )
        };
        let chest = 2. - 0.16;
        assert!(blocked(1., chest));
        assert!(blocked(1., chest - 0.5 * DEPTH_MARGIN));
        assert!(!blocked(1., chest - 2. * DEPTH_MARGIN));
        assert!(!blocked(0.2, 3.));
    }

    #[test]
    fn falling_cube_uses_bottom_center_and_blocks_from_inside() {
        let blocked =
            |eye, limit| obstructed(eye, FORWARD, limit, empty(), [[-16, 8, -64]].into_iter());
        assert!(blocked([-0.5, 1., 0.], 1.5));
        assert!(blocked([0., 1.25, 0.], 1.5 - 0.5 * DEPTH_MARGIN));
        assert!(!blocked([-0.5, 1., 0.], 1.5 - 2. * DEPTH_MARGIN));
        assert!(!blocked([-0.5, 0.2, 0.], 3.));
        assert!(blocked([-0.5, 0.5, -2.], 0.));
    }

    #[test]
    fn an_obstacle_after_a_miss_still_blocks_the_full_use_range() {
        let blocks = [[20, 0, -64], [0, 0, -160]];
        let blocked =
            |limit| obstructed([0., 0.5, 0.], FORWARD, limit, empty(), blocks.into_iter());
        assert!(!blocked(3.));
        assert!(blocked(4.5));
    }

    #[test]
    fn malformed_segments_do_not_authorize_an_action() {
        for (eye, ray, limit) in [
            ([0.; 3], FORWARD, f64::NAN),
            ([0.; 3], FORWARD, -1.),
            ([f64::INFINITY; 3], FORWARD, 1.),
            ([0.; 3], [0.; 3], 1.),
        ] {
            assert!(obstructed(eye, ray, limit, empty(), empty()));
        }
    }
}
