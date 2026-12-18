// SPDX-License-Identifier: GPL-3.0-only
//! Compare the public upload counter against actual offscreen pixels.

use kestrel_render::{Quad, RenderError, Renderer};

type Pixel = [u8; 4];
const CLEAR: Pixel = [0; 4];
const RED: Pixel = [255, 0, 0, 255];
const GREEN: Pixel = [0, 255, 0, 255];
const BLUE: Pixel = [0, 0, 255, 255];
const WHITE: Pixel = [255; 4];
const GOLD: Pixel = [255, 180, 0, 255];

fn dot(x: u8, rgba: Pixel) -> Quad {
    Quad {
        rect: [f32::from(x), 0., 1., 1.],
        rgba,
    }
}

#[track_caller]
fn check(renderer: &mut Renderer, quads: &[Quad], bytes: usize, pixels: [Pixel; 5]) {
    let actual = renderer.render(quads).unwrap();
    assert_eq!(actual, pixels.as_flattened());
    assert_eq!(renderer.last_upload_bytes(), bytes);
}

#[test]
fn middle_edits_preserve_neighbors_and_rejected_frames_do_not_commit() {
    let mut renderer = Renderer::new(5, 1).unwrap();
    assert_eq!(renderer.last_upload_bytes(), 0);
    let mut row = [
        dot(0, RED),
        dot(1, GREEN),
        dot(2, BLUE),
        dot(3, WHITE),
        dot(4, GOLD),
    ];
    let initial = [RED, GREEN, BLUE, WHITE, GOLD];
    check(&mut renderer, &row, 100, initial);
    check(&mut renderer, &row, 0, initial);

    // Only the packed color word changes. The following rejected frame has
    // already packed a changed prefix by the time its bad rectangle is seen.
    row[2].rgba = RED;
    let edited = [RED, GREEN, RED, WHITE, GOLD];
    check(&mut renderer, &row, 4, edited);
    let mut invalid = row;
    invalid[0].rgba = BLUE;
    invalid[4].rect[0] = f32::NAN;
    assert_eq!(renderer.render(&invalid), Err(RenderError::InvalidRect));
    assert_eq!(renderer.last_upload_bytes(), 4);
    check(&mut renderer, &row, 0, edited);

    row[1].rgba = GOLD;
    row[3].rgba = GREEN;
    // The two color words lie at offsets 36 and 76 in the instance buffer.
    check(&mut renderer, &row, 44, [RED, GOLD, RED, GREEN, GOLD]);
}

#[test]
fn draw_length_changes_independently_of_resident_bytes() {
    let mut renderer = Renderer::new(5, 1).unwrap();
    let row = [dot(0, RED), dot(1, GREEN), dot(2, BLUE), dot(3, WHITE)];
    let full = [RED, GREEN, BLUE, WHITE, CLEAR];
    check(&mut renderer, &row, 80, full);
    check(
        &mut renderer,
        &row[..2],
        0,
        [RED, GREEN, CLEAR, CLEAR, CLEAR],
    );
    check(&mut renderer, &[], 0, [CLEAR; 5]);
    check(&mut renderer, &row, 0, full);
    // Edit a short prefix, then re-expose the retained tail without a write.
    let mut changed = row;
    changed[1].rgba = WHITE;
    check(
        &mut renderer,
        &changed[..2],
        4,
        [RED, WHITE, CLEAR, CLEAR, CLEAR],
    );
    check(&mut renderer, &changed, 0, [RED, WHITE, BLUE, WHITE, CLEAR]);
    check(&mut renderer, &row, 4, full);

    // Insert an overlapping dot in the middle. Reversing the order should
    // reveal the green dot again without changing the visible coverage.
    let mut layered = [row[0], row[1], dot(1, GOLD), row[2], row[3]];
    check(&mut renderer, &layered, 60, [RED, GOLD, BLUE, WHITE, CLEAR]);
    layered.reverse();
    check(&mut renderer, &layered, 100, full);
    check(&mut renderer, &layered, 0, full);
}
