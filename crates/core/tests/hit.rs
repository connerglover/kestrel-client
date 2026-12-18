// SPDX-License-Identifier: GPL-3.0-only
//! Pointer candidates for synthetic paint stacks. No input is dispatched.

use kestrel_core::hit::{Target, hit};
use kestrel_core::viewport::Viewport;

#[test]
fn clipped_overlaps_match_all_paint_orders_at_fractional_scales() {
    let controls = [
        Target {
            id: 900,
            rect: [0.5, 0.5, 6.0, 3.5],
            clip: [-0.5, 1.5, 6.5, 3.5],
        },
        Target {
            id: 1,
            rect: [2.0, -1.0, 4.5, 5.0],
            clip: [1.5, 1.0, 5.5, 2.0],
        },
        Target {
            id: 12,
            rect: [1.0, 2.0, 6.0, 4.0],
            clip: [1.5, 1.0, 1.5, 3.5],
        },
    ];
    // Manually intersect each pair in half-logical-pixel units. Multiplying
    // by quarter-scale units gives exact eighths of a physical pixel.
    let edges = [[1, 3, 12, 8], [4, 2, 13, 6], [3, 4, 6, 9]];
    for scale in [4, 5, 6, 8] {
        let view = Viewport::new(10, 7, scale as f32 / 4.0).unwrap();
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let stack = order.map(|index| controls[index]);
            for x in -1..=80 {
                for y in -1..=56 {
                    let point = [x as f32 / 8.0, y as f32 / 8.0];
                    let expected = order.iter().rev().find_map(|&index| {
                        let [left, top, right, bottom] = edges[index];
                        let inside = (left * scale..(right * scale).min(80)).contains(&x)
                            && (top * scale..(bottom * scale).min(56)).contains(&y);
                        inside.then_some(controls[index].id)
                    });
                    assert_eq!(
                        hit(view, point, &stack),
                        expected,
                        "scale {scale}/4, order {order:?}, point {point:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn adjacent_clips_assign_the_exact_seam_to_only_one_control() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let view = Viewport::new(100, 100, scale).unwrap();
        let seam = 12.25_f32 * scale;
        for axis in 0..2 {
            let rect = [0.0, 0.0, 32.0, 32.0];
            let mut first = Target {
                id: 4,
                rect,
                clip: rect,
            };
            let mut second = Target {
                id: 5,
                rect,
                clip: rect,
            };
            first.clip[axis + 2] = 12.25;
            second.clip[axis] = 12.25;
            second.clip[axis + 2] = 19.75;
            for (position, id) in [(seam.next_down(), 4), (seam, 5), (seam.next_up(), 5)] {
                let mut point = [1.0, 1.0];
                point[axis] = position;
                assert_eq!(hit(view, point, &[first, second]), Some(id));
                assert_eq!(hit(view, point, &[second, first]), Some(id));
            }
        }
    }
}

#[test]
fn touching_in_view_clips_have_no_area_and_leave_the_underlying_target_visible() {
    let view = Viewport::new(64, 64, 1.25).unwrap();
    let backing = Target {
        id: 21,
        rect: [0.0, 0.0, 40.0, 40.0],
        clip: [0.0, 0.0, 40.0, 40.0],
    };
    let overlay = Target {
        id: 22,
        rect: [4.0, 2.0, 8.5, 8.0],
        clip: [12.5, 2.0, 4.0, 8.0],
    };
    let seam = 15.625_f32;
    for x in [seam.next_down(), seam, seam.next_up()] {
        assert_eq!(hit(view, [x, 5.0], &[backing, overlay]), Some(21));
    }
}
