// SPDX-License-Identifier: GPL-3.0-only
//! Pixel fixtures use the same device through redraws, resizing and clears.

use kestrel_render::{Quad, RenderError, Renderer, graph::bars};

const NORMAL: [u8; 4] = [40, 136, 151, 255];
const SLOW: [u8; 4] = [218, 109, 33, 255];
const OVERLAY: [u8; 4] = [55, 65, 91, 255];

#[track_caller]
fn check(frame: &[u8], expected: [&[u8; 8]; 4]) {
    assert_eq!(frame.len(), 8 * 4 * 4);
    for (y, row) in expected.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            let pixel = match cell {
                b'.' => [0; 4],
                b'n' => NORMAL,
                b's' => SLOW,
                b'x' => OVERLAY,
                _ => panic!("invalid fixture"),
            };
            let offset = (y * 8 + x) * 4;
            assert_eq!(frame[offset..offset + 4], pixel, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn chart_pixels_follow_sample_heights_clipping_and_draw_order() -> Result<(), RenderError> {
    let mut gpu = Renderer::new(8, 4)?;
    let mut frame = bars(&[1, 2, 4, 5], [0., 0., 8., 4.], 4, NORMAL, SLOW);
    check(
        &gpu.render(&frame)?,
        [b"....nnss", b"....nnss", b"..nnnnss", b"nnnnnnss"],
    );

    frame.push(Quad {
        rect: [3., 1., 4., 2.],
        rgba: OVERLAY,
    });
    check(
        &gpu.render(&frame)?,
        [b"....nnss", b"...xxxxs", b"..nxxxxs", b"nnnnnnss"],
    );

    // The chart extends one pixel past each side of the viewport.
    let clipped = bars(&[7, 3, 0, 4, 6], [-1., -1., 10., 6.], 6, NORMAL, SLOW);
    check(
        &gpu.render(&clipped)?,
        [b"s......n", b"s....nnn", b"snn..nnn", b"snn..nnn"],
    );

    // Three samples share each pixel. Only the middle sample in each triple
    // covers a pixel center. Uncovered pixels must clear on the narrower draw.
    let narrow = bars(&[5, 2, 0, 0, 5, 0], [3., 0., 2., 4.], 4, NORMAL, SLOW);
    check(
        &gpu.render(&narrow)?,
        [b"....s...", b"....s...", b"...ns...", b"...ns..."],
    );
    check(&gpu.render(&[])?, [b"........"; 4]);
    Ok(())
}
