//! A manual click needs known air along the entire closed segment.

use super::DEPTH_MARGIN;

pub(super) fn clear(
    eye: [f64; 3],
    direction: [f64; 3],
    distance: f64,
    state: impl Fn([i32; 3]) -> Option<u16>,
) -> bool {
    let norm_squared = direction.iter().map(|d| d * d).sum::<f64>();
    if !(0.0..=3.0).contains(&distance)
        || !(0.999_999..=1.000_001).contains(&norm_squared)
        || !eye
            .iter()
            .all(|v| (-32_000_000.0..=32_000_000.0).contains(v))
    {
        return false;
    }

    // Projection rounds the section-local eye to f32. A wall slightly
    // beside the ray or just behind its end can still cover the center.
    // Gather with extra padding so endpoint rounding cannot skip a slab.
    let limit = distance + DEPTH_MARGIN;
    let span = |axis: usize| {
        let start = eye[axis];
        let end = direction[axis].mul_add(limit, start);
        let pad = 2. * DEPTH_MARGIN;
        (start.min(end) - pad).floor() as i32..=(start.max(end) + pad).floor() as i32
    };
    for x in span(0) {
        for y in span(1) {
            for z in span(2) {
                let cell = [x, y, z];
                let min = cell.map(|v| f64::from(v) - DEPTH_MARGIN);
                let max = cell.map(|v| f64::from(v) + 1. + DEPTH_MARGIN);
                if super::box_entry(eye, direction, min, max).is_some_and(|t| t <= limit)
                    && state(cell) != Some(0)
                {
                    return false;
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{DEPTH_MARGIN, clear};

    #[test]
    fn both_sides_of_chunk_seams_require_known_air() {
        for sign in [-1., 1.] {
            let eye = [15.5 * sign, 4.5, 0.5];
            let direction = [sign, 0., 0.];
            let across = |x: i32| !(-16..16).contains(&x);
            assert!(clear(eye, direction, 0.49, |[x, _, _]| (!across(x)).then_some(0)));
            for obstruction in [None, Some(1), Some(16)] {
                assert!(!clear(eye, direction, 0.5, |[x, _, _]| {
                    if across(x) { obstruction } else { Some(0) }
                }));
            }
        }
    }

    #[test]
    fn a_closed_endpoint_checks_the_far_cell_despite_rounding() {
        for (start, dx, plane) in [(-0.75_f64, 0.6_f64, 0), (-1.01, 0.68, 1)] {
            let distance = (f64::from(plane) - start) / dx;
            for sign in [-1., 1.] {
                let eye = [sign * start, 4.5, 0.5];
                let ray = [sign * dx, 0., (1. - dx * dx).sqrt()];
                let far = if sign > 0. { plane } else { -plane - 1 };
                let state = |[x, _, _]: [i32; 3]| (x != far).then_some(0);
                assert!(clear(eye, ray, distance - 4. * DEPTH_MARGIN, state));
                assert!(!clear(eye, ray, distance.next_down(), state));
                assert!(!clear(eye, ray, distance, state));
            }
        }
    }

    #[test]
    fn parallel_rays_require_clearance_on_the_rounded_side_of_a_wall() {
        for sign in [-1., 1.] {
            let wall = if sign > 0. { 15 } else { -16 };
            for obstruction in [None, Some(16), Some(20 << 4)] {
                let passes = |gap| {
                    let eye = [sign * (15. - gap), 4.5, 0.5];
                    clear(eye, [0., 0., 1.], 3., |p| {
                        if p == [wall, 4, 2] {
                            obstruction
                        } else {
                            Some(0)
                        }
                    })
                };
                assert!(!passes(1e-8));
                assert!(!passes(DEPTH_MARGIN * 0.5));
                assert!(passes(DEPTH_MARGIN * 1.5));
            }
        }
    }

    #[test]
    fn a_corner_touch_checks_all_eight_cells_and_skips_unrelated_cells() {
        let eye = [0.5; 3];
        let direction = [1.0 / 3.0_f64.sqrt(); 3];
        for x in 0..=1 {
            for y in 0..=1 {
                for z in 0..=1 {
                    assert!(!clear(eye, direction, 3., |p| (p != [x, y, z]).then_some(0)));
                }
            }
        }
        assert!(clear(eye, direction, 3., |p| (p != [0, 1, 2]).then_some(0)));
    }

    #[test]
    fn a_ray_along_a_face_checks_both_sides_including_the_eye() {
        let eye = [-16., 4.5, 0.5];
        for x in [-17, -16] {
            for z in 0..=3 {
                assert!(!clear(eye, [0., 0., 1.], 3., |p| (p != [x, 4, z]).then_some(0)));
            }
        }
    }

    #[test]
    fn a_target_at_the_eye_still_requires_known_air() {
        let eye = [0.25, 4.5, 8.5];
        let ray = [1., 0., 0.];
        assert!(!clear(eye, ray, 0., |_| None));
        assert!(clear(eye, ray, 0., |p| (p == [0, 4, 8]).then_some(0)));
    }

    #[test]
    fn invalid_rays_never_query_terrain() {
        let eye = [0.5; 3];
        let direction = [1., 0., 0.];
        for (start, ray, length) in [
            (eye, direction, 3.01),
            (eye, direction, -1.),
            (eye, direction, f64::NAN),
            (eye, [0.; 3], 1.),
            (eye, [f64::INFINITY; 3], 1.),
            ([f64::NAN; 3], direction, 1.),
        ] {
            assert!(!clear(start, ray, length, |_| panic!("invalid ray")));
        }
    }
}
