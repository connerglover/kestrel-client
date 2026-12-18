// SPDX-License-Identifier: GPL-3.0-only
//! Read-only targeting against a caller-defined grid of solid unit cubes.
//!
//! Behavioral references in the supplied 1.8.9 tree under net/minecraft:
//! entity/Entity.java:1113 (eye, look and reach), world/World.java:689
//! (floor coordinates and starting cell), block/Block.java:483 (nearest
//! intersected face) and util/math/Vec3d.java:89–140 (segment limits).
//!
//! This traversal measures absolute distance from the origin. It advances all
//! exactly tied axes together and includes the endpoint, without the reference's
//! boundary nudges or small-component cutoff. A corner touch alone cannot select
//! a side neighbor. No partial shapes, fluid rules, entities or miss records.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub block: [i32; 3],
    /// Outward unit normal of the selected face.
    pub normal: [i32; 3],
    /// Euclidean distance from the origin in block units.
    pub distance: f64,
}

fn face(block: [i32; 3], axis: usize, sign: i32, distance: f64) -> Hit {
    let mut normal = [0; 3];
    normal[axis] = sign;
    Hit {
        block,
        normal,
        distance,
    }
}

/// Trace a segment up to 64 blocks. Normalize any finite, nonzero direction
/// so reach is independent of vector scale. Invalid inputs and empty segments
/// return no hit without querying the grid. Each origin component must lie
/// within ±30,000,000. The caller supplies occupancy even at the world edge.
///
/// Start in the floored cell. A ray inside a solid selects its first exit
/// face. Starting exactly on a nonparallel face gives distance zero. Ties
/// between faces of a selected block use X, then Y, then Z.
pub fn cast(
    origin: [f64; 3],
    direction: [f64; 3],
    reach: f64,
    solid: impl Fn(i32, i32, i32) -> bool,
) -> Option<Hit> {
    if !(0.0..=64.0).contains(&reach)
        || reach == 0.0
        || !origin
            .iter()
            .all(|v| (-30_000_000.0..=30_000_000.0).contains(v))
        || !direction.into_iter().all(f64::is_finite)
    {
        return None;
    }
    // Scaling first avoids overflow and underflow when squaring components.
    let scale = direction.into_iter().map(f64::abs).fold(0.0, f64::max);
    if scale == 0.0 {
        return None;
    }
    let scaled = direction.map(|v| v / scale);
    let length = scaled.iter().map(|v| v * v).sum::<f64>().sqrt();
    let unit = scaled.map(|v| v / length);
    let step = unit.map(|v| i32::from(v > 0.0) - i32::from(v < 0.0));
    let mut cell = origin.map(|v| v.floor() as i32);
    let inside = solid(cell[0], cell[1], cell[2]);
    if inside {
        for axis in 0..3 {
            if step[axis] != 0 && origin[axis] == f64::from(cell[axis]) {
                return Some(face(cell, axis, -1, 0.0));
            }
        }
    }

    let crossing = |axis: usize, index: i32| {
        if step[axis] == 0 {
            return f64::INFINITY;
        }
        let boundary = index + i32::from(step[axis] > 0);
        (f64::from(boundary) - origin[axis]) / unit[axis]
    };
    let mut next: [f64; 3] = std::array::from_fn(|i| crossing(i, cell[i]));
    // A unit vector crosses at most 64 planes plus an initial boundary per axis.
    for _ in 0..3 * 65 {
        let mut axis = 0;
        for i in 1..3 {
            if next[i] < next[axis] {
                axis = i;
            }
        }
        let distance = next[axis];
        if distance > reach {
            return None;
        }
        if inside {
            return Some(face(cell, axis, step[axis], distance));
        }
        for i in 0..3 {
            if next[i] == distance {
                cell[i] += step[i];
                next[i] = crossing(i, cell[i]);
            }
        }
        if solid(cell[0], cell[1], cell[2]) {
            return Some(face(cell, axis, -step[axis], distance));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_faces_and_inclusive_reach() {
        for axis in 0..3 {
            for sign in [-1, 1] {
                let mut direction = [0.0; 3];
                direction[axis] = 12.0 * f64::from(sign);
                let mut block = [0; 3];
                block[axis] = sign * 3;
                let solid = |x, y, z| [x, y, z] == block;
                assert_eq!(cast([0.5; 3], direction, 2.499, solid), None);
                let hit = cast([0.5; 3], direction, 2.5, solid).unwrap();
                assert_eq!(hit.block, block);
                assert_eq!(hit.distance, 2.5);
                let mut normal = [0; 3];
                normal[axis] = -sign;
                assert_eq!(hit.normal, normal);
            }
        }
    }

    #[test]
    fn negative_integer_boundary_and_first_solid() {
        let hit = cast([-2.0, -0.4, 0.7], [-1.0, 0.0, -0.0], 4.0, |x, y, z| {
            x <= -3 && y == -1 && z == 0
        })
        .unwrap();
        assert_eq!(hit.block, [-3, -1, 0]);
        assert_eq!(hit.normal, [1, 0, 0]);
        assert_eq!(hit.distance, 0.0);
    }

    #[test]
    fn starting_cell_requires_a_face_within_reach() {
        let solid = |_, _, _| true;
        let dir = [0.0, -1.0, 0.0];
        assert_eq!(cast([0.5; 3], dir, 0.49, solid), None);
        let exit = cast([0.5; 3], dir, 0.5, solid).unwrap();
        assert_eq!(exit.normal, [0, -1, 0]);
        assert_eq!(exit.distance, 0.5);
        let boundary = cast([0.0; 3], dir, 1.0, solid).unwrap();
        assert_eq!(boundary.block, [0; 3]);
        assert_eq!(boundary.distance, 0.0);
    }

    #[test]
    fn corner_crossing_skips_grazed_cells_and_breaks_face_ties() {
        let hit = cast([0.5; 3], [-1.0, 1.0, 1.0], 2.0, |x, y, z| {
            [x, y, z] != [0; 3]
        })
        .unwrap();
        assert_eq!(hit.block, [-1, 1, 1]);
        assert_eq!(hit.normal, [1, 0, 0]);
        assert!((hit.distance - 3.0_f64.sqrt() / 2.0).abs() < 1e-12);
    }

    #[test]
    fn scale_extremes_and_coordinate_limits() {
        for magnitude in [f64::from_bits(1), f64::MAX] {
            let hit = cast([30_000_000.0; 3], [0.0, 0.0, magnitude], 64.0, |_, _, z| {
                z == 30_000_064
            })
            .unwrap();
            assert_eq!(hit.distance, 64.0);
            assert_eq!(hit.normal, [0, 0, -1]);
        }
    }

    #[test]
    fn rejects_invalid_segments_before_lookup() {
        let never = |_, _, _| panic!("unexpected grid lookup");
        for reach in [f64::NAN, f64::INFINITY, -1.0, 0.0, 64.001] {
            assert_eq!(cast([0.5; 3], [1.0; 3], reach, never), None);
        }
        for value in [-30_000_001.0, 30_000_001.0, f64::INFINITY, f64::NAN] {
            assert_eq!(cast([0.0, value, 0.0], [1.0; 3], 2.0, never), None);
        }
        for value in [0.0, f64::NAN, f64::NEG_INFINITY] {
            assert_eq!(cast([0.5; 3], [value, 0.0, 0.0], 2.0, never), None);
        }
    }
}
