//! First-person camera math in degrees, using the supplied reference under
//! `net/minecraft/`. Axis conventions follow `entity/Entity.java:1084–1100`
//! and `client/render/GameRenderer.java:605–625`. The perspective reference
//! at `client/render/GameRenderer.java:649–650` uses width / height.
//!
//! The caller supplies final angles and vertical FOV. This diagnostic projection
//! omits interpolation, bobbing, camera effects, clipping and third-person views.
//! Native f64 trigonometry does not reproduce the reference lookup table bitwise.

/// Unit look vector. Zero yaw faces +Z, positive yaw turns toward −X and
/// positive pitch looks down. Nonfinite angles default individually to zero.
pub fn direction(yaw: f32, pitch: f32) -> [f64; 3] {
    ray(yaw, pitch, 0.0, 0.0)
}

/// Unit ray through a pixel center. Coordinates start at the top left.
/// Return the center direction for an empty viewport, an out-of-range pixel
/// or a vertical FOV outside the open interval (0°, 180°).
pub fn pixel(yaw: f32, pitch: f32, fov: f32, size: [u32; 2], xy: [u32; 2]) -> [f64; 3] {
    let [width, height] = size;
    let [x, y] = xy;
    if x >= width || y >= height || !(fov > 0.0 && fov < 180.0) {
        return direction(yaw, pitch);
    }
    // Square pixels. Both axes scale with viewport height, so a wider
    // viewport adds horizontal coverage without changing the vertical span.
    let scale = (0.5 * f64::from(fov).to_radians()).tan() / f64::from(height);
    let right = (2.0 * f64::from(x) + 1.0 - f64::from(width)) * scale;
    let up = (f64::from(height) - 2.0 * f64::from(y) - 1.0) * scale;
    ray(yaw, pitch, right, up)
}

fn rotation(angle: f32) -> (f64, f64) {
    // Exact cardinal directions keep axis-aligned rays on voxel boundaries.
    match f64::from(angle).rem_euclid(360.0) {
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        value if value.is_finite() => value.to_radians().sin_cos(),
        _ => (0.0, 1.0),
    }
}

fn ray(yaw: f32, pitch: f32, right: f64, up: f64) -> [f64; 3] {
    // Rotate the image-plane point (-right, up, 1) by pitch, then yaw.
    // This also defines the screen axes when looking straight up or down.
    let (sp, cp) = rotation(pitch);
    let (sy, cy) = rotation(yaw);
    let forward = cp + up * sp;
    let length = (1.0 + right * right + up * up).sqrt();
    [
        (-right * cy - forward * sy) / length,
        (up * cp - sp) / length,
        (forward * cy - right * sy) / length,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: [f64; 3], expected: [f64; 3]) {
        for (a, e) in actual.into_iter().zip(expected) {
            assert!((a - e).abs() < 1e-12, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn rotation_axes_and_center_agree() {
        assert_eq!(direction(0.0, 0.0), [0.0, 0.0, 1.0]);
        assert_eq!(direction(90.0, 0.0), [-1.0, 0.0, 0.0]);
        assert_eq!(direction(-90.0, 0.0), [1.0, 0.0, 0.0]);
        assert_eq!(direction(540.0, 0.0), [0.0, 0.0, -1.0]);
        assert_eq!(direction(42.0, 90.0), [0.0, -1.0, 0.0]);
        assert_eq!(direction(-72.0, -90.0), [0.0, 1.0, 0.0]);
        let diagonal = 0.75_f64.sqrt();
        close(direction(90.0, 30.0), [-diagonal, -0.5, 0.0]);
        close(
            pixel(90.0, 30.0, 70.0, [9, 5], [4, 2]),
            [-diagonal, -0.5, 0.0],
        );
    }

    #[test]
    fn vertical_fov_and_half_pixel_offsets() {
        // At 90 degrees each corner center is 1/2 unit off both axes.
        let k = 1.0 / 6.0_f64.sqrt();
        close(pixel(0.0, 0.0, 90.0, [2, 2], [0, 0]), [k, k, 2.0 * k]);
        close(pixel(0.0, 0.0, 90.0, [2, 2], [1, 1]), [-k, -k, 2.0 * k]);
        close(pixel(0.0, 0.0, 90.0, [6, 2], [2, 0]), [k, k, 2.0 * k]);
        close(pixel(90.0, 90.0, 90.0, [2, 2], [0, 0]), [-k, -2.0 * k, k]);
    }

    #[test]
    fn extreme_viewports_remain_finite_and_normalized() {
        let max = u32::MAX;
        for (size, xy) in [
            ([max, 1], [max - 1, 0]),
            ([1, max], [0, max - 1]),
            ([max, max], [max - 1, max - 1]),
        ] {
            let [x, y, z] = pixel(31.7, -86.0, 179.999, size, xy);
            assert!((x * x + y * y + z * z - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn invalid_projection_falls_back_to_center() {
        let center = direction(35.0, -4.0);
        for fov in [0.0, -10.0, 180.0, f32::INFINITY, f32::NAN] {
            assert_eq!(pixel(35.0, -4.0, fov, [8, 8], [0, 0]), center);
        }
        for size in [[0, 8], [8, 0], [4, 8], [8, 4]] {
            assert_eq!(pixel(35.0, -4.0, 65.0, size, [4, 4]), center);
        }
        assert_eq!(direction(f32::NAN, 90.0), [0.0, -1.0, 0.0]);
        assert_eq!(direction(-90.0, f32::INFINITY), [1.0, 0.0, 0.0]);
    }
}
