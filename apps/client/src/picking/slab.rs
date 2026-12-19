//! Intersect a forward ray with three closed axis-aligned slabs.

/// Return the first nonnegative t for origin + t * direction. With a unit
/// direction this is the distance to the box. Boundary contact counts.
pub(super) fn box_entry(
    origin: [f64; 3],
    direction: [f64; 3],
    min: [f64; 3],
    max: [f64; 3],
) -> Option<f64> {
    if direction == [0.; 3] {
        return None;
    }
    let mut enter = 0.0_f64;
    let mut exit = f64::INFINITY;
    for axis in 0..3 {
        let (o, d, lo, hi) = (origin[axis], direction[axis], min[axis], max[axis]);
        if lo > hi || ![o, d, lo, hi].into_iter().all(f64::is_finite) {
            return None;
        }
        // Outside and parallel or pointing away. Test before division so
        // even a tiny negative exit cannot round to an apparent hit at zero.
        if (o < lo && d <= 0.) || (o > hi && d >= 0.) {
            return None;
        }
        if d == 0. {
            continue;
        }
        let time = |plane: f64| {
            let delta = plane - o;
            if delta.is_finite() {
                delta / d
            } else {
                // Opposite finite extremes may overflow the subtraction.
                (plane * 0.5 - o * 0.5) / (d * 0.5)
            }
        };
        let (near, far) = if d > 0. { (lo, hi) } else { (hi, lo) };
        enter = enter.max(time(near));
        exit = exit.min(time(far));
        if enter > exit {
            return None;
        }
    }
    enter.is_finite().then_some(enter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(origin: [f64; 3], direction: [f64; 3]) -> Option<f64> {
        box_entry(origin, direction, [0.; 3], [1.; 3])
    }

    #[test]
    fn signed_directions_use_the_latest_entry_and_earliest_exit() {
        assert_eq!(unit([-2., 3.5, 0.5], [2., -2., 0.]), Some(1.25));
        assert_eq!(unit([-2., 4., 0.5], [2., -2., 0.]), Some(1.5));
        assert_eq!(unit([-2., 5., 0.5], [2., -2., 0.]), None);
        assert_eq!(unit([0.5; 3], [-2., 1., 3.]), Some(0.));
        assert_eq!(unit([0.5, 0.5, -1.], [0., 0., -1.]), None);
    }

    #[test]
    fn parallel_faces_and_single_point_contacts_are_inclusive() {
        assert_eq!(unit([0., 1., 3.], [-0., 0., -1.]), Some(2.));
        assert_eq!(unit([0., 1., 1.], [0., 0., 1.]), Some(0.));
        assert_eq!(unit([-1., 0., 0.5], [1., 1., 0.]), Some(1.));
        assert_eq!(unit([-f64::EPSILON, 1., 3.], [-0., 0., -1.]), None);
        assert_eq!(unit([0., 1. + f64::EPSILON, 3.], [0., 0., -1.]), None);
    }

    #[test]
    fn rejects_stationary_nonfinite_and_reversed_inputs() {
        assert_eq!(unit([0.5; 3], [-0., 0., 0.]), None);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(unit([0., bad, 0.], [1., 0., 0.]), None);
            assert_eq!(unit([0.; 3], [1., bad, 0.]), None);
            assert_eq!(box_entry([0.; 3], [1.; 3], [bad; 3], [1.; 3]), None);
            assert_eq!(box_entry([0.; 3], [1.; 3], [0.; 3], [bad; 3]), None);
        }
        assert_eq!(box_entry([0.; 3], [1.; 3], [1.; 3], [0.; 3]), None);
    }

    #[test]
    fn extreme_finite_inputs_preserve_representable_entry_times() {
        let tiny = f64::from_bits(1);
        assert_eq!(unit([-tiny, 0., 0.], [tiny, 0., 0.]), Some(1.));
        assert_eq!(unit([-1., 0., 0.], [tiny, 0., 0.]), None);
        let big = f64::MAX;
        assert_eq!(
            box_entry([-big; 3], [big; 3], [big * 0.5; 3], [big; 3]),
            Some(1.5)
        );
    }
}
