use kestrel_scene::gpu::Camera;

/// World-space unit ray through the center of the rendered viewport.
pub(super) fn direction(camera: Camera) -> Option<[f64; 3]> {
    // Use the renderer's camera checks. Aspect ratio does not move the center.
    camera.frustum([1, 1]).ok()?;
    // Form the same f32 W row as Camera::project before widening. Recomputing
    // sin/cos in f64 can put the ray on the other side of a grazing edge.
    let (sy, cy) = camera.yaw.sin_cos();
    let (sp, cp) = camera.pitch.sin_cos();
    let forward = [sy * cp, sp, -cy * cp].map(f64::from);
    let length = forward.iter().map(|x| x * x).sum::<f64>().sqrt();
    Some(forward.map(|x| x / length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::Session;
    use kestrel_protocol::pose::Pose;

    #[test]
    fn rendered_center_follows_server_yaw_and_pitch() {
        let half_diagonal = std::f64::consts::FRAC_1_SQRT_2;
        for (yaw, pitch, expected) in [
            (0., 0., [0., 0., 1.]),
            (90., 0., [-1., 0., 0.]),
            (180., 0., [0., 0., -1.]),
            (270., 0., [1., 0., 0.]),
            (0., 90., [0., -1., 0.]),
            (90., -90., [0., 1., 0.]),
            (225., 45., [0.5, -half_diagonal, -0.5]),
        ] {
            let pose = Pose {
                feet: [29_999_999.5, 64., -29_999_999.5],
                yaw,
                pitch,
            };
            let camera = Session::camera_for(pose, 1.62, 1., 128.).unwrap();
            let ray = direction(camera).unwrap();
            let length_squared = ray.iter().map(|x| x * x).sum::<f64>();
            assert!((length_squared - 1.).abs() < 1e-14);
            for (actual, target) in ray.into_iter().zip(expected) {
                // The viewport stores the original angles as f32 radians.
                assert!((actual - target).abs() < 2e-7, "{pose:?} gave {ray:?}");
            }
        }
    }

    #[test]
    fn diagonal_ray_reaches_a_grazing_corner_at_the_rendered_angle() {
        let camera = Camera {
            eye: [0.5, 0.5, -0.5],
            yaw: std::f32::consts::FRAC_PI_4,
            pitch: 0.,
            fov_y: 1.,
            near: 0.05,
            far: 128.,
        };
        // At this f32 angle the renderer rounds sin and cos to the same
        // value. Recomputing in f64 leaves the cell before reaching z=-1.
        let ray = direction(camera).unwrap();
        let entry = super::super::box_entry(camera.eye, ray, [0., 0., -2.], [1., 1., -1.]);
        assert!((entry.unwrap() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-14);
    }

    #[test]
    fn rejects_nonfinite_camera_data() {
        let camera = Camera {
            eye: [0.; 3],
            yaw: 0.,
            pitch: 0.,
            fov_y: 1.,
            near: 0.05,
            far: 128.,
        };
        assert!(
            direction(Camera {
                yaw: f32::NAN,
                ..camera
            })
            .is_none()
        );
        assert!(
            direction(Camera {
                pitch: f32::INFINITY,
                ..camera
            })
            .is_none()
        );
        assert!(
            direction(Camera {
                eye: [0., f64::NEG_INFINITY, 0.],
                ..camera
            })
            .is_none()
        );
    }
}
