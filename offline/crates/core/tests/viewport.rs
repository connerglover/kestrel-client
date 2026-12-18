// SPDX-License-Identifier: GPL-3.0-only
//! Compare a presented viewport against independent fixed-point geometry.

use kestrel_core::viewport::Viewport;

#[test]
fn fractional_scales_match_integer_clipping_on_both_axes() {
    // Half-unit logical coordinates times quarter-unit scale give eighths
    // of a physical pixel. Keep all expected boundaries exact until the end.
    let origins = [-64, -13, -1, 0, 1, 7, 11, 16, 25, 51, 52];
    for zoom in [2, 3, 4, 5, 6, 7, 8, 12, 16] {
        let view = Viewport::new(13, 7, zoom as f32 / 4.0).unwrap();
        for x in origins {
            for y in origins {
                for (w, h) in [(1, 1), (13, 7), (8, 27), (90, 1), (1, 90), (120, 120)] {
                    let left = (x * zoom).clamp(0, 13 * 8);
                    let top = (y * zoom).clamp(0, 7 * 8);
                    let right = ((x + w) * zoom).clamp(0, 13 * 8);
                    let bottom = ((y + h) * zoom).clamp(0, 7 * 8);
                    let expected = (right > left && bottom > top)
                        .then(|| [left, top, right - left, bottom - top].map(|n| n as f32 / 8.0));
                    let rect = [x, y, w, h].map(|n| n as f32 / 2.0);
                    assert_eq!(view.physical_rect(rect), expected, "{zoom}/4 {rect:?}");
                }
            }
        }
    }
}

#[test]
fn adjacent_physical_coordinates_stay_on_the_correct_side_of_each_edge() {
    let tiny = 0.0_f32.next_up();
    let x = 100.0_f32.next_down();
    let y = 37.0_f32.next_down();
    for scale in [0.75, 1.0, 1.5, 2.25, 4.0] {
        let view = Viewport::new(100, 37, scale).unwrap();
        assert_eq!(view.logical([-0.0, 0.0]), Some([0.0, 0.0]));
        assert!(view.logical([x, y]).is_some());
        for point in [[-tiny, y], [x, -tiny], [100.0, y], [x, 37.0]] {
            assert_eq!(view.logical(point), None);
        }
    }
    let view = Viewport::new(100, 37, 1.0).unwrap();
    assert_eq!(
        view.physical_rect([x, y, 1.0, 1.0]),
        Some([x, y, 100.0 - x, 37.0 - y])
    );
}

#[test]
fn inverse_mapping_matches_one_rounding_of_pixel_centers() {
    for scale in [0.6_f32, 1.1, 1.33, 1.875, 2.4] {
        let view = Viewport::new(1921, 1081, scale).unwrap();
        for n in 0..1921 {
            let point = [n as f32 + 0.5, (n % 1081) as f32 + 0.5];
            let expected = point.map(|p| (f64::from(p) / f64::from(scale)) as f32);
            assert_eq!(view.logical(point), Some(expected), "{scale} {point:?}");
        }
    }
}

#[test]
fn resizing_and_changing_dpi_keep_old_snapshots_independent() {
    let first = Viewport::new(320, 180, 1.0).unwrap();
    let second = Viewport::new(480, 270, 1.5).unwrap();
    let control = [200.0, 100.0, 20.0, 20.0];
    assert_eq!(
        second.physical_rect(control),
        Some([300.0, 150.0, 30.0, 30.0])
    );
    assert_eq!(second.logical([324.0, 162.0]), Some([216.0, 108.0]));
    assert_eq!(first.logical([324.0, 162.0]), None);
    assert_eq!(first.physical_rect(control), Some(control));
}

#[test]
fn largest_exact_integer_viewport_preserves_the_last_pixel() {
    let limit = 1_u32 << 24;
    let view = Viewport::new(limit, limit, 2.0).unwrap();
    let last = 16_777_215.0;
    let origin = view.logical([last, last]).unwrap();
    assert_eq!(origin, [8_388_607.5; 2]);
    assert_eq!(
        view.physical_rect([origin[0], origin[1], 1.0, 1.0]),
        Some([last, last, 1.0, 1.0])
    );
    assert!(Viewport::new(limit + 1, limit, 2.0).is_none());
    assert!(Viewport::new(limit, limit + 1, 2.0).is_none());
}
