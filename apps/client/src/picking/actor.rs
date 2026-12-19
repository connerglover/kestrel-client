//! Intersections with the displayed cuboids in crates/scene/src/solid.wgsl.
use super::box_entry;
use kestrel_scene::gpu::Actor;
use std::{array::from_fn, f64::consts::TAU};

type Point = [f64; 3];

// Center and full size, in the shader's part order.
struct Part(Point, Point);

const PILOT: [Part; 8] = [
    Part([0., 0.99, 0.], [0.46, 0.68, 0.32]),
    Part([0., 1.57, 0.], [0.44, 0.45, 0.43]),
    Part([0., 1.60, 0.19], [0.39, 0.135, 0.08]),
    Part([0., 1.21, 0.], [0.49, 0.115, 0.35]),
    Part([-0.315, 1., 0.], [0.17, 0.62, 0.25]),
    Part([0.315, 1., 0.], [0.17, 0.62, 0.25]),
    Part([-0.124, 0.325, 0.], [0.218, 0.65, 0.25]),
    Part([0.124, 0.325, 0.], [0.218, 0.65, 0.25]),
];

const ANIMAL: [Part; 8] = [
    Part([0., 0.82, 0.], [0.79, 0.78, 1.16]),
    Part([0., 1.01, 0.64], [0.53, 0.55, 0.48]),
    Part([0., 0.91, 0.89], [0.40, 0.20, 0.15]),
    Part([0., 1.16, 0.61], [0.77, 0.11, 0.16]),
    Part([-0.255, 0.23, -0.415], [0.20, 0.46, 0.22]),
    Part([0.255, 0.23, -0.415], [0.20, 0.46, 0.22]),
    Part([-0.255, 0.23, 0.415], [0.20, 0.46, 0.22]),
    Part([0.255, 0.23, 0.415], [0.20, 0.46, 0.22]),
];

fn angle(byte: u8) -> (f64, f64) {
    (f64::from(byte) * (TAU / 256.)).sin_cos()
}

pub(super) fn distance(actor: Actor, eye: Point, direction: Point) -> Option<f64> {
    let style = actor.style & 127;
    let parts = if style == 0 { &PILOT } else { &ANIMAL };
    let scale = match style {
        0 if actor.style & 128 != 0 => [1., 0.86, 1.],
        1 => [0.90, 0.72, 0.86],
        _ => [1.; 3],
    };
    let eye: Point = from_fn(|i| eye[i] - f64::from(actor.position[i]) / 32.);
    let (s, c) = angle(actor.yaw);
    let body = |[x, y, z]: Point| [x * c + z * s, y, z * c - x * s];
    let body_ray = (body(eye), body(direction));

    // The neck follows body yaw. Undo absolute head yaw, then pitch, around
    // that anchor. Scaling the boxes keeps the ray parameter in world units.
    let pivot: Point = from_fn(|i| parts[1].0[i] * scale[i]);
    let anchor = [-pivot[2] * s, pivot[1], pivot[2] * c];
    let (sy, cy) = angle(actor.head_yaw);
    let (sp, cp) = angle(actor.pitch);
    let head = |[x, y, z]: Point| {
        let depth = z * cy - x * sy;
        [x * cy + z * sy, y * cp + depth * sp, depth * cp - y * sp]
    };
    let head_ray = (head(from_fn(|i| eye[i] - anchor[i])), head(direction));

    parts
        .iter()
        .enumerate()
        .filter_map(|(index, Part(center, size))| {
            let ((origin, ray), offset) = if matches!(index, 1 | 2) || (style != 0 && index == 3) {
                (head_ray, pivot)
            } else {
                (body_ray, [0.; 3])
            };
            let corner =
                |side: f64| from_fn(|i| (center[i] + side * size[i]) * scale[i] - offset[i]);
            box_entry(origin, ray, corner(-0.5), corner(0.5))
        })
        .reduce(f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PILOT: Actor = Actor {
        position: [0; 3],
        style: 0,
        yaw: 0,
        head_yaw: 0,
        pitch: 0,
    };
    const BACK: Point = [0., 0., -1.];

    fn hit(actor: Actor, eye: Point, direction: Point, expected: f64) {
        let actual = distance(actor, eye, direction).unwrap();
        assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
    }

    #[test]
    fn gaps_between_legs_stay_open() {
        for style in [0, 128, 1, 2, 3] {
            let actor = Actor { style, ..PILOT };
            assert_eq!(distance(actor, [0., 0.2, 2.], BACK), None);
        }
        hit(PILOT, [0.124, 0.2, 2.], BACK, 1.875);
        hit(Actor { style: 2, ..PILOT }, [0.255, 0.2, 2.], BACK, 1.475);
        let small = Actor { style: 1, ..PILOT };
        assert_eq!(distance(small, [0.33, 0.2, 2.], BACK), None);
        assert_eq!(distance(PILOT, [0., 1., 0.], BACK), Some(0.));
        assert_eq!(distance(PILOT, [0., 1., -2.], BACK), None);
    }

    #[test]
    fn pilot_trim_turns_with_body_but_animal_ears_turn_with_head() {
        let pilot = Actor { yaw: 32, ..PILOT };
        let q = std::f64::consts::FRAC_1_SQRT_2;
        hit(pilot, [-2. * q, 1.21, 2. * q], [q, 0., -q], 1.825);
        let animal = Actor {
            style: 3,
            head_yaw: 64,
            ..PILOT
        };
        hit(animal, [0., 1.16, 2.], BACK, 0.975);
    }

    #[test]
    fn pilot_visor_turns_independently_and_lowers_with_crouch() {
        let pilot = Actor {
            position: [-48, 64, 16],
            head_yaw: 64,
            ..PILOT
        };
        let eye = [-3.5, 3.60, 0.5];
        let right = [1., 0., 0.];
        hit(pilot, eye, right, 1.77);
        let crouched = Actor {
            style: 128,
            ..pilot
        };
        assert_eq!(distance(crouched, eye, right), None);
        hit(crouched, [-3.5, 2. + 1.60 * 0.86, 0.5], right, 1.77);
    }

    #[test]
    fn animal_snout_follows_rotated_neck_and_independent_pitch() {
        for (style, height, length) in [(1, 0.72, 0.86), (2, 1., 1.), (3, 1., 1.)] {
            let animal = Actor {
                style,
                yaw: 64,
                pitch: 192,
                ..PILOT
            };
            let eye = [-0.64 * length, 3., 0.10 * height];
            hit(
                animal,
                eye,
                [0., -1., 0.],
                3. - 1.01 * height - 0.325 * length,
            );
        }
    }

    #[test]
    fn oblique_scaled_snout_preserves_sub_block_position_at_world_edges() {
        let pig = Actor {
            position: [959_999_999, 2048, -959_999_999],
            style: 1,
            yaw: 96,      // Body faces northwest.
            head_yaw: 32, // Head faces southwest.
            pitch: 224,   // Raised 45 degrees.
        };
        // Construct a ray two blocks along the head's local +Z from the
        // snout centerline. Scale the vertical offset before rotating it.
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let neck = [-0.64 * 0.86 * q, 1.01 * 0.72, -0.64 * 0.86 * q];
        let up = [0.5, q, -0.5];
        let inward = [0.5, -q, -0.5];
        let eye = from_fn(|i| {
            f64::from(pig.position[i]) / 32. + (neck[i] - 0.10 * 0.72 * up[i] - 2. * inward[i])
        });
        let depth = distance(pig, eye, inward).unwrap();
        // The world-space eye rounds to a few billionths of a block here.
        assert!((depth - (2. - 0.325 * 0.86)).abs() < 1e-8, "{depth}");
    }
}
