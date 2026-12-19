//! Convert the entry of a unit block into a single face and local cursor.
use super::DEPTH_MARGIN;
use kestrel_protocol::framing::BlockHit;

pub(super) fn hit(eye: [f64; 3], ray: [f64; 3], cell: [i32; 3], distance: f64) -> Option<BlockHit> {
    if !distance.is_finite() || distance <= 0. {
        return None;
    }
    let mut face = None;
    let mut cursor = [0; 3];
    for axis in 0..3 {
        let min = f64::from(cell[axis]);
        let local = eye[axis] - min;
        let d = ray[axis];
        let fraction = d.mul_add(distance, local);
        if fraction > DEPTH_MARGIN && fraction < 1. - DEPTH_MARGIN {
            // A cardinal angle stored in f32 radians can drift just below
            // a sixteenth. Preserve exact grid lines on the stationary axes.
            let tangent = if d.abs() <= f64::from(f32::EPSILON) && (local * 16.).fract() == 0. {
                local
            } else {
                // Account for rounding of the input direction before the
                // product, especially when it nearly cancels the offset.
                fraction + f64::EPSILON * d.abs() * distance
            };
            cursor[axis] = (tangent * 16.).floor() as u8;
            continue;
        }
        // Only the entry plane is allowed near a boundary. Even a parallel
        // tangent close to an edge makes the selected face ambiguous.
        if face.is_some() || !d.is_finite() || d == 0. {
            return None;
        }
        let side = u8::from(d < 0.);
        let entry = (min + f64::from(side) - eye[axis]) / d;
        if !entry.is_finite() || (entry - distance).abs() > 8. * f64::EPSILON * distance {
            return None;
        }
        face = Some([4, 0, 2][axis] + side);
        cursor[axis] = 16 * side;
    }
    Some(BlockHit {
        position: cell,
        face: face?,
        cursor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_faces_at_signed_world_positions() {
        for cell in [[-29_999_999, 64, 15], [17, 0, -29_999_999]] {
            for (axis, direction, face, normal) in [
                (1, 1., 0, 0),
                (1, -1., 1, 16),
                (2, 1., 2, 0),
                (2, -1., 3, 16),
                (0, 1., 4, 0),
                (0, -1., 5, 16),
            ] {
                let mut eye = cell.map(|n| f64::from(n) + 0.5);
                eye[axis] -= direction * 2.;
                let mut ray = [0.; 3];
                ray[axis] = direction;
                let actual = hit(eye, ray, cell, 1.5).unwrap();
                let mut expected = [8; 3];
                expected[axis] = normal;
                assert_eq!(actual.position, cell);
                assert_eq!(actual.face, face);
                assert_eq!(actual.cursor, expected);
            }
        }
    }

    #[test]
    fn cursor_floors_tangents_and_preserves_cardinal_grid_lines() {
        let actual = hit([-2.5, 0.499_999, -3.], [0.6, 0., 0.8], [-2, 0, -2], 1.25).unwrap();
        assert_eq!((actual.face, actual.cursor), (2, [4, 7, 0]));
        for yaw in [std::f32::consts::PI, -std::f32::consts::PI] {
            let (s, c) = yaw.sin_cos();
            let ray = [f64::from(s), 0., -f64::from(c)];
            let actual = hit([0.5, 0.5, -2.], ray, [0; 3], -2. / f64::from(c)).unwrap();
            assert_eq!(actual.cursor, [8, 8, 0]);
        }
    }

    #[test]
    fn reject_ambiguous_edges_from_either_side() {
        let ray = [0., 0., 1.];
        for x in [0., DEPTH_MARGIN, 1. - DEPTH_MARGIN, 1.] {
            assert!(hit([x, 0.5, -1.], ray, [0; 3], 1.).is_none());
        }
        let q = std::f64::consts::FRAC_1_SQRT_2;
        assert!(hit([-q, 0.5, -q], [q, 0., q], [0; 3], 1.).is_none());
        let valid = hit([2. * DEPTH_MARGIN, 0.99, -1.], ray, [0; 3], 1.).unwrap();
        assert_eq!(valid.cursor, [0, 15, 0]);
    }

    #[test]
    fn reject_exits_interior_and_inexact_entries() {
        let ray = [0., 0., 1.];
        for distance in [0., 1. - 1e-6, 1.5, 2., f64::NAN, f64::INFINITY] {
            assert!(hit([0.5, 0.5, -1.], ray, [0; 3], distance).is_none());
        }
        assert!(hit([0.5; 3], ray, [0; 3], 0.5).is_none());
        assert!(hit([0.5, 0.5, -1.], [0., 0., f64::NAN], [0; 3], 1.).is_none());
    }
}
