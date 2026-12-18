// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use kestrel_core::hit::{PixelTargets, Target};
use kestrel_core::viewport::Viewport;

const FULL: Target = Target {
    id: 1,
    rect: [0.0, 0.0, 8.0, 8.0],
    clip: [0.0, 0.0, 8.0, 8.0],
};

#[test]
fn invalid_rect_or_clip_rejects_the_whole_list_in_either_order() {
    let view = Viewport::new(16, 16, 2.0).unwrap();
    let reject = |bounds| {
        for target in [
            Target {
                id: 2,
                rect: bounds,
                ..FULL
            },
            Target {
                id: 2,
                clip: bounds,
                ..FULL
            },
        ] {
            assert!(
                PixelTargets::new(view, &[target, FULL]).is_none(),
                "{target:?}"
            );
            assert!(
                PixelTargets::new(view, &[FULL, target]).is_none(),
                "{target:?}"
            );
        }
    };
    for field in 0..4 {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            let mut bounds = FULL.rect;
            bounds[field] = value;
            reject(bounds);
        }
    }
    for axis in 0..2 {
        for length in [0.0, -1.0] {
            let mut bounds = FULL.rect;
            bounds[axis + 2] = length;
            reject(bounds);
        }
        for origin in [-8.0, 8.0] {
            let mut bounds = FULL.rect;
            bounds[axis] = origin;
            reject(bounds);
        }
    }
}

#[test]
fn validate_ids_and_count_before_discarding_unsampled_targets() {
    let view = Viewport::new(8, 8, 1.0).unwrap();
    let tiny = Target {
        rect: [0.0, 0.0, 0.5, 0.5],
        ..FULL
    };
    assert!(PixelTargets::new(view, &[tiny]).unwrap().rects().is_empty());
    assert!(PixelTargets::new(view, &[Target { id: 0, ..tiny }]).is_none());
    assert!(PixelTargets::new(view, &[tiny, FULL]).is_none());
    assert!(PixelTargets::new(view, &[FULL, tiny]).is_none());
    let targets: Vec<_> = (1..=4097).map(|id| Target { id, ..tiny }).collect();
    assert!(PixelTargets::new(view, &targets[..4096]).is_some());
    assert!(PixelTargets::new(view, &targets).is_none());
}

#[test]
fn out_of_range_coordinates_never_clamp_to_the_nearest_pixel() {
    let view = Viewport::new(8, 8, 1.0).unwrap();
    let targets = PixelTargets::new(view, &[FULL]).unwrap();
    assert_eq!(targets.at([0.0; 2]), Some(1));
    assert_eq!(targets.at([8.0_f32.next_down(); 2]), Some(1));
    for value in [
        0.0_f32.next_down(),
        8.0,
        f32::MAX,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        assert_eq!(targets.at([value, 1.0]), None);
        assert_eq!(targets.at([1.0, value]), None);
    }
}

#[test]
fn subpixel_intersection_is_visible_only_when_it_contains_the_center() {
    let view = Viewport::new(8, 8, 1.0).unwrap();
    let mut sliver = Target {
        id: 2,
        rect: [-0.5, -0.5, 1.0, 1.0],
        clip: [0.5, 0.5, 0.25, 0.25],
    };
    for length in [1.0_f32.next_down(), 1.0] {
        sliver.rect[2..].fill(length);
        let targets = PixelTargets::new(view, &[FULL, sliver]).unwrap();
        assert_eq!(targets.rects(), &[(1, FULL.rect)]);
        assert_eq!(targets.at([0.5; 2]), Some(1));
    }
    sliver.rect[2..].fill(1.0_f32.next_up());
    let targets = PixelTargets::new(view, &[FULL, sliver]).unwrap();
    assert_eq!(
        targets.rects(),
        &[(1, FULL.rect), (2, [0.0, 0.0, 1.0, 1.0])]
    );
    assert_eq!(targets.at([0.0; 2]), Some(2));
    assert_eq!(targets.at([1.0_f32.next_down(); 2]), Some(2));
    assert_eq!(targets.at([1.0, 0.0]), Some(1));
}

#[test]
fn adjacent_clips_share_a_single_snapped_boundary_in_both_axes() {
    let view = Viewport::new(10, 10, 1.25).unwrap();
    for axis in 0..2 {
        // The seam lies on the center of physical pixel 2 at exactly 2.5.
        // Only moving past that center transfers the pixel to the first clip.
        for (edge, boundary) in [
            (2.0_f32.next_down(), 2.0_f32),
            (2.0, 2.0),
            (2.0_f32.next_up(), 3.0),
        ] {
            let mut first = FULL;
            let mut second = Target { id: 2, ..FULL };
            first.clip[axis + 2] = edge;
            second.clip[axis] = edge;
            for order in [[first, second], [second, first]] {
                let targets = PixelTargets::new(view, &order).unwrap();
                let mut point = [0.5; 2];
                point[axis] = boundary.next_down();
                assert_eq!(targets.at(point), Some(1));
                point[axis] = boundary;
                assert_eq!(targets.at(point), Some(2));
            }
        }
    }
}
