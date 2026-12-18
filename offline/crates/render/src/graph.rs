// SPDX-License-Identifier: GPL-3.0-only

//! Caller-styled frame duration geometry. No measurement or presentation logic.

use crate::Quad;

const HISTORY: usize = 240;

/// Place up to 240 recent samples, oldest to newest, across `[x, y, width, height]`.
/// Zero duration keeps its slot. Times above the ceiling fill the slot and use
/// `slow`. An empty input, zero ceiling or invalid geometry yields no bars.
pub fn bars(
    samples_us: &[u64],
    rect: [f32; 4],
    ceiling_us: u64,
    color: [u8; 4],
    slow: [u8; 4],
) -> Vec<Quad> {
    let [x, y, width, height] = rect;
    let (right, bottom) = (x + width, y + height);
    if samples_us.is_empty()
        || ceiling_us == 0
        || ![x, y, right, bottom].into_iter().all(f32::is_finite)
        || right <= x
        || bottom <= y
    {
        return Vec::new();
    }

    let recent = &samples_us[samples_us.len().saturating_sub(HISTORY)..];
    let mut result = Vec::with_capacity(recent.len());
    let mut left = x;
    for (i, &sample) in recent.iter().enumerate() {
        // Share each edge with the next bar instead of accumulating rounding.
        let position = (i + 1) as f64 / recent.len() as f64;
        let edge = (f64::from(x) + f64::from(width) * position) as f32;
        let fraction = sample.min(ceiling_us) as f64 / ceiling_us as f64;
        let top = (f64::from(y) + f64::from(height) * (1.0 - fraction)) as f32;
        let rect = [left, top, edge - left, bottom - top];
        if left >= edge || !(left + rect[2]).is_finite() || !(top + rect[3]).is_finite() {
            return Vec::new();
        }
        result.push(Quad {
            rect,
            rgba: if sample > ceiling_us { slow } else { color },
        });
        left = edge;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORMAL: [u8; 4] = [46, 82, 129, 170];
    const SLOW: [u8; 4] = [175, 81, 29, 255];

    #[test]
    fn draws_from_baseline_with_a_distinct_overflow_color() {
        let q = bars(&[0, 5, 20, u64::MAX], [-3., 2., 10., 8.], 20, NORMAL, SLOW);
        assert_eq!(q.len(), 4);
        assert_eq!(q[0].rect, [-3., 10., 2.5, 0.]);
        assert_eq!(q[1].rect, [-0.5, 8., 2.5, 2.]);
        assert_eq!(q[2].rect, [2., 2., 2.5, 8.]);
        assert_eq!(q[3].rect, [4.5, 2., 2.5, 8.]);
        assert!(q[..3].iter().all(|bar| bar.rgba == NORMAL));
        assert_eq!(q[3].rgba, SLOW);
    }

    #[test]
    fn retains_the_latest_240_in_order() {
        let history: Vec<_> = (0..1000).collect();
        let q = bars(&history, [0., 0., 120., 1000.], 1000, NORMAL, SLOW);
        assert_eq!(q.len(), 240);
        for (i, bar) in q.iter().enumerate() {
            let n = i as f32;
            assert_eq!(bar.rect, [0.5 * n, 240. - n, 0.5, 760. + n]);
        }
    }

    #[test]
    fn rejects_invalid_or_unrepresentable_geometry() {
        let valid = [0., 0., 10., 8.];
        assert!(bars(&[], valid, 1, NORMAL, SLOW).is_empty());
        assert!(bars(&[1], valid, 0, NORMAL, SLOW).is_empty());
        for rect in [
            [0., 0., 0., 1.],
            [0., 0., 1., -1.],
            [f32::NAN, 0., 1., 1.],
            [0., 0., f32::INFINITY, 1.],
            [0., f32::MAX, 1., f32::MAX],
            [16_777_216., 0., 2., 1.],
        ] {
            assert!(bars(&[1, 2], rect, 1, NORMAL, SLOW).is_empty());
        }
    }
}
