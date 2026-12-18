// SPDX-License-Identifier: GPL-3.0-only
//! Coordinate conversion for one presented viewport. The caller checks the
//! frame and focus epochs and subtracts the viewport's physical origin first.

/// Immutable geometry shared by drawing and hit testing. Physical coordinates
/// start at the upper left. The right and bottom edges are excluded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    width: f32,
    height: f32,
    scale: f32,
}

impl Viewport {
    /// Scale is physical pixels per logical pixel. Require every integer pixel
    /// boundary to be representable and the inverse mapping to stay finite.
    pub fn new(width: u32, height: u32, scale: f32) -> Option<Self> {
        let dimensions = 1..=1 << f32::MANTISSA_DIGITS;
        if !dimensions.contains(&width)
            || !dimensions.contains(&height)
            || !scale.is_finite()
            || scale <= 0.0
            || !(width.max(height) as f32 / scale).is_finite()
        {
            return None;
        }
        Some(Self {
            width: width as f32,
            height: height as f32,
            scale,
        })
    }

    /// Reject out-of-bounds input instead of snapping it onto a control.
    pub fn logical(&self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        if !(0.0..self.width).contains(&x) || !(0.0..self.height).contains(&y) {
            return None;
        }
        Some([x / self.scale, y / self.scale])
    }

    /// Convert and clip a logical [x, y, width, height] without pixel rounding.
    /// Empty, inverted or non-finite rectangles have no visible result.
    pub fn physical_rect(&self, rect: [f32; 4]) -> Option<[f32; 4]> {
        let [left, top, right, bottom] = self.edges(rect)?.map(|v| v as f32);
        if left >= right || top >= bottom {
            return None;
        }
        Some([left, top, right - left, bottom - top])
    }

    // Preserve the far edges without a lossy subtract/add round trip.
    pub(crate) fn edges(&self, [x, y, w, h]: [f32; 4]) -> Option<[f64; 4]> {
        let clip = |origin: f32, length: f32, limit: f32| {
            let start = f64::from(origin) * f64::from(self.scale);
            let end = (f64::from(origin) + f64::from(length)) * f64::from(self.scale);
            if !(start as f32).is_finite() || !(end as f32).is_finite() || length <= 0.0 {
                return None;
            }
            let low = start.max(0.0);
            let high = end.min(f64::from(limit));
            (low < high).then_some((low, high))
        };
        let (left, right) = clip(x, w, self.width)?;
        let (top, bottom) = clip(y, h, self.height)?;
        Some([left, top, right, bottom])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_usable_geometry_and_inverse() {
        for scale in [0.0, -1.0, f32::INFINITY, f32::NAN, f32::from_bits(1)] {
            assert!(Viewport::new(800, 600, scale).is_none());
        }
        for (w, h) in [(0, 1), (1, 0), (u32::MAX, 1), (1, 16_777_217)] {
            assert!(Viewport::new(w, h, 1.0).is_none());
        }
        assert!(Viewport::new(1, 1, 0.5).is_some());
    }

    #[test]
    fn points_obey_half_open_physical_edges_before_scaling() {
        let view = Viewport::new(150, 75, 1.5).unwrap();
        assert_eq!(view.logical([0.0, 0.0]), Some([0.0, 0.0]));
        assert_eq!(view.logical([149.25, 74.25]), Some([99.5, 49.5]));
        for point in [[-0.1, 1.0], [1.0, -0.1], [150.0, 0.0], [0.0, 75.0]] {
            assert_eq!(view.logical(point), None);
        }
    }

    #[test]
    fn clipped_bounds_keep_subpixels_and_match_the_presented_scale() {
        let view = Viewport::new(100, 80, 1.25).unwrap();
        let rect = view.physical_rect([-4.0, 1.0, 10.0, 80.0]).unwrap();
        assert_eq!(rect, [0.0, 1.25, 7.5, 78.75]);
        assert_eq!(view.logical([rect[0], rect[1]]), Some([0.0, 1.0]));
        assert_eq!(
            view.physical_rect([79.0, -2.0, 9.0, 4.0]),
            Some([98.75, 0.0, 1.25, 2.5])
        );
        assert_eq!(
            view.physical_rect([-80.0, -64.0, 240.0, 192.0]),
            Some([0.0, 0.0, 100.0, 80.0])
        );
    }

    #[test]
    fn touching_an_edge_does_not_create_a_visible_rectangle() {
        let view = Viewport::new(100, 80, 2.0).unwrap();
        for rect in [
            [-1.0, 0.0, 1.0, 1.0],
            [0.0, -1.0, 1.0, 1.0],
            [50.0, 0.0, 1.0, 1.0],
            [0.0, 40.0, 1.0, 1.0],
            [5.0, 5.0, -1.0, 1.0],
            [5.0, 5.0, 1.0, 0.0],
            [5.0, 5.0, f32::EPSILON, 1.0],
            [0.0, 0.0, f32::MAX, 1.0],
        ] {
            assert_eq!(view.physical_rect(rect), None);
        }
    }

    #[test]
    fn clipping_never_hides_non_finite_input() {
        let view = Viewport::new(100, 80, 1.0).unwrap();
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(view.logical([invalid, 0.0]), None);
            assert_eq!(view.logical([0.0, invalid]), None);
            for field in 0..4 {
                let mut rect = [1.0; 4];
                rect[field] = invalid;
                assert_eq!(view.physical_rect(rect), None);
            }
        }
    }
}
