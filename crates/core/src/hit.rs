// SPDX-License-Identifier: GPL-3.0-only
//! Geometry for a single presented surface. A hit identifies a candidate only.
//! The trusted caller checks focus, frame, enabled state and action authority.

use crate::viewport::Viewport;
use std::collections::HashSet;

// Per-surface expanded node ceiling in docs/clients.md.
const MAX_TARGETS: usize = 4096;

/// A visible control and its accumulated ancestor clip. Both rectangles use
/// logical `[x, y, width, height]`, relative to the viewport origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: u64,
    pub rect: [f32; 4],
    pub clip: [f32; 4],
}

/// A single-sample opaque control list shared by painting and picking.
/// Build once per presented viewport. Omit hidden, transparent and offscreen
/// controls before construction. Do not round or re-clip the output quads.
pub struct PixelTargets {
    view: Viewport,
    rects: Vec<(u64, [f32; 4])>,
}

impl PixelTargets {
    pub fn new(view: Viewport, targets: &[Target]) -> Option<Self> {
        if targets.len() > MAX_TARGETS {
            return None;
        }
        let mut seen = HashSet::with_capacity(targets.len());
        let mut rects = Vec::with_capacity(targets.len());
        // Centers at i + 0.5 inside [low, high). Use f64 for the subtraction
        // to preserve the direction of a one-ULP difference near a center.
        let snap = |edge: f64| (edge - 0.5).ceil() as f32;
        for target in targets {
            if target.id == 0 || !seen.insert(target.id) {
                return None;
            }
            let [x, y, r, b] = view.edges(target.rect)?;
            let [cx, cy, cr, cb] = view.edges(target.clip)?;
            let left = snap(x.max(cx));
            let top = snap(y.max(cy));
            let right = snap(r.min(cr));
            let bottom = snap(b.min(cb));
            if left < right && top < bottom {
                rects.push((target.id, [left, top, right - left, bottom - top]));
            }
        }
        Some(Self { view, rects })
    }

    /// Physical rectangles in back-to-front order for the renderer.
    pub fn rects(&self) -> &[(u64, [f32; 4])] {
        &self.rects
    }

    pub fn at(&self, physical: [f32; 2]) -> Option<u64> {
        self.view.logical(physical)?;
        let [x, y] = physical;
        self.rects.iter().rev().find_map(|&(id, [l, t, w, h])| {
            ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then_some(id)
        })
    }
}

/// Continuous geometry for unsnapped layout. Use PixelTargets for pixel picking.
/// Pick the topmost control in paint order. The caller omits hidden and
/// offscreen controls. Fail the entire query on malformed visible geometry,
/// zero or duplicate IDs, or an oversized list. No input is synthesized.
pub fn hit(view: Viewport, physical: [f32; 2], back_to_front: &[Target]) -> Option<u64> {
    if back_to_front.len() > MAX_TARGETS {
        return None;
    }
    view.logical(physical)?;
    // Round each transformed edge once. Reconstructing right or bottom as
    // origin + (edge - origin) can open a gap or overlap at a shared seam.
    let [x, y] = physical;
    let contains = |rect| {
        let [left, top, right, bottom] = view.edges(rect)?.map(|edge| edge as f32);
        if left >= right || top >= bottom {
            return None;
        }
        Some((left..right).contains(&x) && (top..bottom).contains(&y))
    };
    let mut seen = HashSet::with_capacity(back_to_front.len());
    let mut candidate = None;
    for target in back_to_front {
        if target.id == 0 || !seen.insert(target.id) {
            return None;
        }
        // Validate both, even if the first rectangle misses.
        let inside = contains(target.rect)?;
        let inside_clip = contains(target.clip)?;
        if inside && inside_clip {
            candidate = Some(target.id);
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: Target = Target {
        id: 7,
        rect: [0.0, 0.0, 80.0, 80.0],
        clip: [0.0, 0.0, 80.0, 80.0],
    };
    const FRONT: Target = Target {
        id: 3,
        rect: [10.0, 10.0, 40.0, 40.0],
        clip: [20.0, 0.0, 60.0, 30.0],
    };

    #[test]
    fn paint_order_and_both_half_open_rectangles_determine_hits() {
        let view = Viewport::new(120, 120, 1.5).unwrap();
        let targets = [BACK, FRONT];
        assert_eq!(hit(view, [30.0, 15.0], &targets), Some(3));
        assert_eq!(hit(view, [30.0, 15.0], &[FRONT, BACK]), Some(7));
        for point in [[29.9, 15.0], [30.0, 14.9], [75.0, 15.0], [30.0, 45.0]] {
            assert_eq!(hit(view, point, &targets), Some(7));
        }
    }

    #[test]
    fn physical_edges_do_not_round_trip_through_logical_space() {
        let view = Viewport::new(100, 100, 1.5).unwrap();
        let inside = 100.0_f32.next_down();
        assert_eq!(hit(view, [inside, inside], &[BACK]), Some(7));
        for point in [
            [100.0, inside],
            [inside, 100.0],
            [-1.0, 0.0],
            [f32::NAN, 0.0],
            [0.0, f32::INFINITY],
        ] {
            assert_eq!(hit(view, point, &[BACK]), None);
        }
    }

    #[test]
    fn invalid_entries_anywhere_cancel_the_whole_query() {
        let view = Viewport::new(100, 100, 1.0).unwrap();
        let point = [1.0, 1.0];
        for invalid in [
            Target { id: 0, ..FRONT },
            Target {
                id: BACK.id,
                ..FRONT
            },
            Target {
                clip: [0.0, 0.0, 0.0, 1.0],
                ..FRONT
            },
            Target {
                rect: [f32::NAN, 0.0, 1.0, 1.0],
                ..FRONT
            },
            Target {
                rect: [0.0, 0.0, 1.0, -1.0],
                ..FRONT
            },
        ] {
            assert_eq!(hit(view, point, &[invalid, BACK]), None);
            assert_eq!(hit(view, point, &[BACK, invalid]), None);
        }
    }

    #[test]
    fn rejects_excess_instead_of_truncating_the_paint_stack() {
        let view = Viewport::new(100, 100, 1.0).unwrap();
        let point = [1.0, 1.0];
        let targets: Vec<_> = (1..=4097).map(|id| Target { id, ..BACK }).collect();
        assert_eq!(hit(view, point, &[]), None);
        assert_eq!(hit(view, point, &targets[..4096]), Some(4096));
        assert_eq!(hit(view, point, &targets), None);
    }
}
