// SPDX-License-Identifier: GPL-3.0-only
//! Run with cargo run --locked --release -p kestrel-render --example upload_ranges
//! Measures instance bytes and synchronous CPU wall time through offscreen readback.
//! The two edits must produce identical pixels. No surface or display timing.

use kestrel_render::{Quad, RenderError, Renderer};
use std::time::Instant;

const WIDTH: usize = 128;
const HEIGHT: usize = 72;
const COUNT: usize = WIDTH * HEIGHT;
const CENTER: usize = COUNT / 2 + WIDTH / 2;
const FULL_BYTES: usize = COUNT * 20;
const WARMUPS: usize = 6;
const ROUNDS: usize = 30;
const BASE_HASH: u64 = 0xdfe4_cb58_0b0d_fb25;
const EDIT_HASH: u64 = 0x3714_fd13_4061_6c5a;

struct Case {
    name: &'static str,
    quads: Vec<Quad>,
    bytes: usize,
    hash: u64,
    samples: Vec<u128>,
}

fn verify(pixels: &[u8], hash: u64) {
    assert_eq!(pixels.len(), COUNT * 4);
    let actual = pixels.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &byte| {
        (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    assert_eq!(actual, hash, "RGBA8 FNV-1a mismatch");
    for (i, &pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = ((i % WIDTH) as u8, (i / WIDTH) as u8);
        let expected = if hash == EDIT_HASH && (x, y) == (64, 36) {
            [255, 192, 48, 255]
        } else {
            [x, y, x ^ y, 255]
        };
        assert_eq!(pixel, expected, "pixel ({x}, {y})");
    }
}

fn main() -> Result<(), RenderError> {
    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    let base: Vec<_> = (0..HEIGHT as u8)
        .flat_map(|y| {
            (0..WIDTH as u8).map(move |x| Quad {
                rect: [f32::from(x), f32::from(y), 1., 1.],
                rgba: [x, y, x ^ y, 255],
            })
        })
        .collect();
    let mut single = base.clone();
    single[CENTER].rgba = [255, 192, 48, 255];
    // Every pixel has one opaque owner. Reversing the list changes every
    // instance slot, from the first x coordinate to the final color word.
    let full = single.iter().rev().copied().collect();
    let mut cases = [
        Case {
            name: "unchanged",
            quads: base.clone(),
            bytes: 0,
            hash: BASE_HASH,
            samples: vec![],
        },
        Case {
            name: "one_color",
            quads: single,
            bytes: 4,
            hash: EDIT_HASH,
            samples: vec![],
        },
        Case {
            name: "full_reorder",
            quads: full,
            bytes: FULL_BYTES,
            hash: EDIT_HASH,
            samples: vec![],
        },
    ];
    verify(&renderer.render(&base)?, BASE_HASH);
    assert_eq!(renderer.last_upload_bytes(), FULL_BYTES);
    for round in 0..WARMUPS + ROUNDS {
        for case in &mut cases {
            let start = Instant::now();
            let pixels = renderer.render(&case.quads)?;
            let elapsed = start.elapsed().as_nanos();
            verify(&pixels, case.hash);
            assert_eq!(renderer.last_upload_bytes(), case.bytes, "{}", case.name);
            if round >= WARMUPS {
                case.samples.push(elapsed);
            }
            // Restore the same starting state outside every measured interval.
            verify(&renderer.render(&base)?, BASE_HASH);
            assert_eq!(
                renderer.last_upload_bytes(),
                case.bytes,
                "restore {}",
                case.name
            );
        }
        cases.rotate_left(1);
    }
    println!(
        "adapter={:?} debug_assertions={} target={WIDTH}x{HEIGHT} quads={COUNT} warmups={WARMUPS} rounds={ROUNDS}",
        renderer.adapter_name(),
        cfg!(debug_assertions)
    );
    println!(
        "Synchronous CPU wall ns through mapped RGBA8 readback, nearest-rank percentiles. Checks and restores excluded."
    );
    for case in cases {
        let mut sorted = case.samples.clone();
        sorted.sort_unstable();
        let percentile = |p: usize| sorted[(ROUNDS * p).div_ceil(100) - 1];
        println!(
            "{} upload_bytes={} rgba8_fnv1a64={:016x} p50_ns={} p95_ns={} samples_ns={:?}",
            case.name,
            case.bytes,
            case.hash,
            percentile(50),
            percentile(95),
            case.samples
        );
    }
    Ok(())
}
