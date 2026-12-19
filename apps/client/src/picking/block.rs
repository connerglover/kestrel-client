//! Distinguish a visible full cube from known air and uncertain terrain.
use super::{DEPTH_MARGIN, box_entry, face};
use crate::blocks::opaque_cube;
use kestrel_protocol::framing::BlockHit;

pub(super) const REACH: f64 = 4.5;

// At server yaw 0, the rendered yaw is -f32::PI. Normalizing its tiny
// residual sine in f64 adds about 1.7e-14 to a 4.5-block axial hit.
// Only the reach comparison gets this allowance, never the face coordinates.
const REACH_ROUNDING: f64 = 20. * f64::EPSILON * REACH;

/// Only a clear segment all the way to reach permits an air action.
/// A nearer unknown cell or ambiguous edge vetoes both kinds of use.
pub(super) fn trace(
    eye: [f64; 3],
    ray: [f64; 3],
    near: f64,
    far: f64,
    state: impl Fn([i32; 3]) -> Option<u16>,
) -> Option<Option<(BlockHit, f64)>> {
    let norm_squared = ray.iter().map(|d| d * d).sum::<f64>();
    if !(0.999_999..=1.000_001).contains(&norm_squared)
        || !eye
            .iter()
            .all(|v| (-32_000_000.0..=32_000_000.0).contains(v))
        || !(0.0..REACH).contains(&near)
        || !far.is_finite()
        || far <= near
    {
        return None;
    }

    // As in terrain::clear, include cells on both sides of a rounded seam.
    // At most six cells per axis. Track the first two padded intersections
    // so an unknown cell behind a closer visible face does not veto it.
    let limit = REACH + DEPTH_MARGIN;
    let span = |axis: usize| {
        let start = eye[axis];
        let end = ray[axis].mul_add(limit, start);
        let pad = 2. * DEPTH_MARGIN;
        (start.min(end) - pad).floor() as i32..=(start.max(end) + pad).floor() as i32
    };
    let mut nearest = f64::INFINITY;
    let mut second = f64::INFINITY;
    let mut candidate = None;
    for x in span(0) {
        for y in span(1) {
            for z in span(2) {
                let cell = [x, y, z];
                let min = cell.map(|v| f64::from(v) - DEPTH_MARGIN);
                let max = cell.map(|v| f64::from(v) + 1. + DEPTH_MARGIN);
                let Some(t) = box_entry(eye, ray, min, max) else {
                    continue;
                };
                if t > limit || t >= second {
                    continue;
                }
                let word = state(cell);
                if word == Some(0) {
                    continue;
                }
                if t < nearest {
                    second = nearest;
                    nearest = t;
                    candidate = Some((cell, word));
                } else {
                    second = t;
                }
            }
        }
    }
    let Some((cell, word)) = candidate else {
        return (far > limit).then_some(None);
    };
    // Padding can only block a click. The hit itself must be exact.
    let min = cell.map(f64::from);
    let distance = box_entry(eye, ray, min, min.map(|v| v + 1.))?;
    // Even inside the rounding band, a face beyond axial reach is too far.
    if distance > REACH && (0..3).any(|i| min[i] - eye[i] > REACH || eye[i] - (min[i] + 1.) > REACH)
    {
        return None;
    }
    if !opaque_cube(word?)
        || distance <= near + DEPTH_MARGIN
        || distance + DEPTH_MARGIN >= far
        || distance > REACH + REACH_ROUNDING
        || distance + DEPTH_MARGIN >= second
    {
        return None;
    }
    Some(Some((face::hit(eye, ray, cell, distance)?, distance)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: [f64; 3] = [0.5, 65.5, 0.5];
    const RAY: [f64; 3] = [0., 0., 1.];

    #[test]
    fn server_yaw_zero_preserves_the_axial_endpoint_only() {
        use crate::{picking::direction::direction, play::Session};
        use kestrel_protocol::pose::Pose;

        let pick = |z| {
            let pose = Pose {
                feet: [0.5, 64., z],
                yaw: 0.,
                pitch: 0.,
            };
            let camera = Session::camera_for(pose, 1.5, 1., 128.).unwrap();
            trace(
                camera.eye,
                direction(camera).unwrap(),
                f64::from(camera.near),
                f64::from(camera.far),
                |[_, _, z]| Some(if z == 5 { 16 } else { 0 }),
            )
        };
        let (hit, distance) = pick(0.5).unwrap().unwrap();
        assert_eq!(hit.position, [0, 65, 5]);
        assert_eq!(hit.cursor, [8, 8, 0]);
        assert!((distance - REACH).abs() <= REACH_ROUNDING);
        assert!(pick(0.5 - 1e-15).is_none());
        assert!(pick(0.5 - 1e-13).is_none());
    }

    #[test]
    fn known_air_requires_the_entire_reach() {
        let air = |_| Some(0);
        assert!(matches!(trace(EYE, RAY, 0.05, 128., air), Some(None)));
        assert!(trace(EYE, RAY, 0.05, 4., air).is_none());
        assert!(trace(EYE, RAY, 0.05, 128., |p| (p != [0, 65, 5]).then_some(0)).is_none());
        let wall = |[_, _, z]: [i32; 3]| Some(if z == 5 { 16 } else { 0 });
        let (hit, distance) = trace(EYE, RAY, 0.05, 128., wall).unwrap().unwrap();
        assert_eq!(distance, REACH);
        assert_eq!(hit.position, [0, 65, 5]);
        assert_eq!(hit.face, 2);
        assert_eq!(hit.cursor, [8, 8, 0]);
        let outside = [0.5, 65.5, 0.49];
        assert!(matches!(trace(outside, RAY, 0.05, 128., wall), Some(None)));
    }

    #[test]
    fn clipped_or_unsupported_foreground_never_exposes_a_hit_behind_it() {
        // Negative direction visits the rear cube first in cell order.
        let ray = [0., 0., -1.];
        for front in [None, Some(20 << 4), Some(u16::MAX), Some(16)] {
            let state = |[_, _, z]: [i32; 3]| match z {
                -1 => front,
                -2 => Some(16),
                _ => Some(0),
            };
            assert!(trace(EYE, ray, 0.55, 128., state).is_none());
            assert!(trace(EYE, ray, 0.05, 0.5, state).is_none());
            let result = trace(EYE, ray, 0.05, 128., state);
            if front == Some(16) {
                assert_eq!(result.unwrap().unwrap().1, 0.5);
            } else {
                assert!(result.is_none());
            }
        }
    }

    #[test]
    fn unknown_behind_a_known_face_is_harmless_but_a_parallel_seam_is_not() {
        let state = |[x, _, z]: [i32; 3]| match (x, z) {
            (16, 2) => Some(16),
            (16, 0..=1) => Some(0),
            _ => None,
        };
        for gap in [0., DEPTH_MARGIN * 0.5, DEPTH_MARGIN * 2.] {
            let result = trace([16. + gap, 65.5, 0.5], RAY, 0.05, 128., state);
            if gap > DEPTH_MARGIN {
                assert_eq!(result.unwrap().unwrap().1, 1.5);
            } else {
                assert!(result.is_none());
            }
        }
    }

    #[test]
    fn an_edge_tie_or_invalid_ray_is_never_air() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            trace(EYE, [half, 0., half], 0.05, 128., |[x, _, z]| {
                Some(if x != z { 16 } else { 0 })
            })
            .is_none()
        );
        for (eye, ray) in [(EYE, [0.; 3]), (EYE, [f64::NAN; 3]), ([f64::MAX; 3], RAY)] {
            assert!(trace(eye, ray, 0.05, 128., |_| panic!("invalid ray")).is_none());
        }
    }
}
