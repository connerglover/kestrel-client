// SPDX-License-Identifier: GPL-3.0-only
//! Compare the public renderer with a word-by-word reference across many frames.

use kestrel_render::{Quad, RenderError, Renderer};

const WIDTH: usize = 128;
const HEIGHT: usize = 8;
const COUNT: usize = 256;

#[derive(Clone, Copy)]
struct Dot {
    x: u8,
    y: u8,
    rgba: [u8; 4],
}

fn verify(
    renderer: &mut Renderer,
    resident: &mut [Option<u32>],
    dots: &[Dot],
) -> Result<usize, RenderError> {
    let mut quads = Vec::with_capacity(dots.len());
    let mut pixels = [[0u8; 4]; WIDTH * HEIGHT];
    let mut first = None;
    let mut end = 0;
    for (slot, &Dot { x, y, rgba }) in dots.iter().enumerate() {
        // Each dot owns a unique pixel even when moved. No edit can be
        // hidden under another instance in the readback.
        let pixel = &mut pixels[usize::from(y) * WIDTH + usize::from(x)];
        assert_eq!(*pixel, [0; 4]);
        *pixel = rgba;
        quads.push(Quad {
            rect: [f32::from(x), f32::from(y), 1., 1.],
            rgba,
        });

        // Integral positions map exactly to distinct clip coordinates on
        // this power-of-two target. Compare logical edges instead of using
        // the production float packing or its prefix/suffix search.
        let (x, y) = (u32::from(x), u32::from(y));
        let fields = [x, y, x + 1, y + 1, u32::from_le_bytes(rgba)];
        for (field, value) in fields.into_iter().enumerate() {
            let word = slot * 5 + field;
            if resident[word].replace(value) != Some(value) {
                first.get_or_insert(word);
                end = word + 1;
            }
        }
    }
    let expected = first.map_or(0, |start| 4 * (end - start));
    let actual = renderer.render(&quads)?;
    assert_eq!(
        renderer.last_upload_bytes(),
        expected,
        "{} dots",
        dots.len()
    );
    assert_eq!(actual.len(), pixels.len() * 4);
    for (i, pixel) in actual.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(*pixel, pixels[i], "pixel {i} with {} dots", dots.len());
    }
    Ok(expected)
}

#[test]
fn changed_words_across_alignment_boundaries() -> Result<(), RenderError> {
    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    let mut resident = [None; COUNT * 5];
    let mut dots: [Dot; COUNT] = std::array::from_fn(|i| Dot {
        x: (i % 64) as u8,
        y: (i / 64) as u8,
        rgba: [i as u8, 31, 127, 255],
    });
    let mut check = |frame: &[Dot]| verify(&mut renderer, &mut resident, frame);
    for count in [12, 13, 51, 52, 64, 128, COUNT] {
        check(&dots[..count])?;
    }
    // End exactly at byte 256, begin there, then span it.
    dots[12].y ^= 4;
    assert_eq!(check(&dots)?, 12);
    dots[12].rgba[2] ^= 1;
    assert_eq!(check(&dots)?, 4);
    dots[12].y ^= 4;
    dots[12].rgba[0] ^= 1;
    assert_eq!(check(&dots)?, 16);
    // Slot 50's color occupies the final word before slot 51.
    dots[50].rgba[1] ^= 1;
    assert_eq!(check(&dots)?, 4);
    // Slot 51 starts at 1020. Its y word starts at 1024.
    dots[51].x ^= 64;
    assert_eq!(check(&dots)?, 12);
    dots[51].y ^= 4;
    assert_eq!(check(&dots)?, 12);
    // The final color ends at exactly 5 KiB. Span all five blocks, then
    // restore just that last word with a four-block unchanged prefix.
    dots[0].x ^= 64;
    dots[255].rgba[0] ^= 1;
    assert_eq!(check(&dots)?, 5 * 1024);
    dots[255].rgba[0] ^= 1;
    assert_eq!(check(&dots)?, 4);

    // Deterministic sparse edits include dormant tail slots. Alternating
    // shorter and longer draws must retain the correct last-written words.
    let mut seed = 0x1989_ba5e_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize
    };
    for round in 0..96 {
        for _ in 0..next() % 8 {
            let dot = &mut dots[next() % COUNT];
            match next() % 5 {
                0 => dot.x ^= 64,
                1 => dot.y ^= 4,
                channel => dot.rgba[channel - 2] ^= 1 << (next() % 8),
            }
        }
        let count = match round % 4 {
            0 => COUNT,
            1 => 12 + next() % 3,
            2 => 50 + next() % 4,
            _ => next() % (COUNT + 1),
        };
        check(&dots[..count])?;
    }
    check(&dots)?;
    assert_eq!(check(&dots)?, 0);
    Ok(())
}
