//! Visibility tests need neither a GPU nor a window.
use kestrel_scene::{
    EDGE, Region,
    gpu::{Camera, Error},
};
use std::f32::consts::{FRAC_PI_2, PI};

const SIDE: f64 = EDGE as f64;
const LO: f64 = i32::MIN as f64 * SIDE;
const HI: f64 = (i32::MAX as f64 + 1.) * SIDE;
const SQUARE: [u32; 2] = [640, 640];
const CAMERA: Camera = Camera {
    eye: [8., 8., 0.],
    yaw: 0.,
    pitch: 0.,
    fov_y: FRAC_PI_2,
    near: 1.,
    far: 96.,
};

// Rotate a world-space point into view space in f64. Compare distances and
// angles directly, independently of the GPU projection and AABB plane tests.
fn inside(camera: Camera, [width, height]: [u32; 2], point: [f64; 3]) -> bool {
    let [x, y, z] = std::array::from_fn(|i| point[i] - camera.eye[i]);
    let (sy, cy) = f64::from(camera.yaw).sin_cos();
    let (sp, cp) = f64::from(camera.pitch).sin_cos();
    let right = x * cy + z * sy;
    let ahead = x * sy - z * cy;
    let up = y * cp - ahead * sp;
    let depth = y * sp + ahead * cp;
    let half_height = depth * (0.5 * f64::from(camera.fov_y)).tan();
    depth >= f64::from(camera.near)
        && depth <= f64::from(camera.far)
        && up.abs() <= half_height
        && right.abs() <= half_height * f64::from(width) / f64::from(height)
}

fn point_in_region(region: Region, fraction: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (f64::from(region[i]) + fraction[i]) * SIDE)
}

#[test]
fn never_culls_a_box_with_a_visible_sample() {
    for (yaw, pitch, fov_y, size) in [
        (0., 0., 0.28, SQUARE),
        (FRAC_PI_2, -0.7, 1.35, [1920, 1080]),
        (-1.9, 0.2, 1.1, [360, 960]),
        (3.2, FRAC_PI_2, 1.25, [1280, 720]),
        (-0.9, -1.5, 2.2, SQUARE),
    ] {
        let camera = Camera {
            eye: [-16.25, -0.75, 13.125],
            yaw,
            pitch,
            fov_y,
            ..CAMERA
        };
        let frustum = camera.frustum(size).unwrap();
        let mut witnesses = 0;
        for x in -9..=9 {
            for y in -9..=9 {
                for z in -9..=9 {
                    let region = [x, y, z];
                    // Eight corners and the center. Lack of an inside sample
                    // says nothing about intersection, e.g. a narrow frustum.
                    let hit = (0..9).any(|mask| {
                        let fraction = if mask == 8 {
                            [0.5; 3]
                        } else {
                            std::array::from_fn(|i| f64::from((mask >> i) & 1))
                        };
                        inside(camera, size, point_in_region(region, fraction))
                    });
                    if hit {
                        assert!(frustum.visible(region), "{camera:?} {size:?} {region:?}");
                        witnesses += 1;
                    }
                }
            }
        }
        assert!(witnesses > 5, "insufficient samples for {camera:?}");
    }
}

#[test]
fn depth_planes_keep_touching_boxes_and_reject_disjoint_ones() {
    let f = Camera {
        near: 32.,
        far: 64.,
        ..CAMERA
    }
    .frustum(SQUARE)
    .unwrap();
    for z in -5..=-2 {
        assert!(f.visible([0, 0, z]), "touching or inside at {z}");
    }
    for z in [-6, -1, 0, 1] {
        assert!(!f.visible([0, 0, z]), "disjoint at {z}");
    }
}

#[test]
fn side_planes_follow_aspect_ratio_and_heading() {
    let f = CAMERA.frustum(SQUARE).unwrap();
    let wide = CAMERA.frustum([1600, 800]).unwrap();
    let tall = CAMERA.frustum([800, 1600]).unwrap();
    for sign in [-1, 1] {
        // Region z=-2 spans depths [16,32], region |x|=3 starts 40 units off axis.
        assert!(!f.visible([sign * 3, 0, -2]));
        assert!(!f.visible([0, sign * 3, -2]));
        assert!(wide.visible([sign * 3, 0, -2]));
        assert!(!wide.visible([0, sign * 3, -2]));
        assert!(f.visible([sign * 2, 0, -2]));
        assert!(!tall.visible([sign * 2, 0, -2]));
    }
    let right = Camera {
        yaw: FRAC_PI_2,
        ..CAMERA
    }
    .frustum(SQUARE)
    .unwrap();
    assert!(right.visible([3, 0, 0]));
    assert!(!right.visible([-3, 0, 0]));
    assert!(!right.visible([0, 0, -3]));
}

#[test]
fn long_range_grazing_box_survives_rounding() {
    let camera = Camera {
        near: 0.001,
        far: 1e6,
        yaw: 0.1,
        eye: [0., 8., 14.55],
        ..CAMERA
    };
    let region = [6268, 0, -62185];
    // The closest edge is less than 0.005 units inside the far plane.
    assert!(inside(
        camera,
        SQUARE,
        point_in_region(region, [0., 0.5, 1.])
    ));
    let f = camera.frustum(SQUARE).unwrap();
    assert!(f.visible(region));
    assert!(!f.visible([6268, 0, -62187]));
}

#[test]
fn narrow_intersection_on_a_distant_side_plane_stays_visible() {
    let camera = Camera {
        far: 1e6,
        fov_y: 1.,
        eye: [9.0221, 8., 0.],
        ..CAMERA
    };
    let region = [9067, 0, -16596];
    let size = [1, 1];
    assert!(inside(camera, size, point_in_region(region, [0., 0.5, 0.])));
    let f = camera.frustum(size).unwrap();
    assert!(f.visible(region));
    assert!(!f.visible([9068, 0, -16596]));
}

#[test]
fn extreme_and_negative_eye_positions_preserve_local_offsets() {
    for base in [i32::MIN, -2097152, -1, 0, i32::MAX - 5] {
        let origin = f64::from(base) * SIDE;
        let camera = Camera {
            eye: [origin + 8., origin + 8., origin + 5. * SIDE - 0.25],
            ..CAMERA
        };
        let f = camera.frustum(SQUARE).unwrap();
        assert!(f.visible([base, base, base]));
        assert!(!f.visible([base, base, base + 5]));
        assert!(!f.visible([base + 4, base, base + 3]));
        let opposite = if base < 0 { i32::MAX } else { i32::MIN };
        assert!(!f.visible([opposite, base, base]));
        assert!(!f.visible([base, base, opposite]));
    }
    for x in [LO, HI.next_down()] {
        let camera = Camera {
            eye: [x; 3],
            ..CAMERA
        };
        assert!(camera.frustum(SQUARE).is_ok());
    }
}

#[test]
fn invalid_dimensions_angles_and_distances_are_rejected() {
    for size in [[0, 1], [1, 0], [0, 0]] {
        assert!(matches!(CAMERA.frustum(size), Err(Error::Size)));
    }
    let reject = |camera: Camera| {
        assert!(
            matches!(camera.frustum(SQUARE), Err(Error::Camera)),
            "{camera:?}"
        );
    };
    for x in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        LO.next_down(),
        HI,
    ] {
        for axis in 0..3 {
            let mut camera = CAMERA;
            camera.eye[axis] = x;
            reject(camera);
        }
    }
    for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        reject(Camera { yaw: x, ..CAMERA });
        reject(Camera { pitch: x, ..CAMERA });
        reject(Camera { fov_y: x, ..CAMERA });
        reject(Camera { near: x, ..CAMERA });
        reject(Camera { far: x, ..CAMERA });
    }
    for fov_y in [-1., 0., 0.009, PI - 0.01, PI] {
        reject(Camera { fov_y, ..CAMERA });
    }
    for (near, far) in [
        (-1., 100.),
        (0.0001, 1.),
        (2., 1.),
        (1., 1.),
        (1., 1.0001),
        (1., 1_000_001.),
    ] {
        reject(Camera {
            near,
            far,
            ..CAMERA
        });
    }
}

#[test]
fn side_plane_cancellation_keeps_visible_corner() {
    let camera = Camera {
        eye: [-0.01, 8., 0.],
        yaw: 0.5,
        pitch: 0.,
        fov_y: 1.,
        near: 1.,
        far: 1e6,
    };
    let region = [-1, 0, -50000];
    assert!(inside(
        camera,
        SQUARE,
        point_in_region(region, [1., 0.5, 0.])
    ));
    let frustum = camera.frustum(SQUARE).unwrap();
    assert!(frustum.visible(region));
    assert!(!frustum.visible([-3, 0, -50000]));
}
