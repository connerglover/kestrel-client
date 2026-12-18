// SPDX-License-Identifier: GPL-3.0-only
//! cargo run --locked --release -p kestrel-render --example completion
//! Paired synchronous offscreen timings. No surface, presentation or FPS estimate.

use kestrel_render::{Quad, RenderError, Renderer};
use std::time::{Duration, Instant};

const HEIGHT: u32 = 180;
const WARMUPS: usize = 5;
const ROUNDS: usize = 30;

fn scene(width: u32) -> Vec<Quad> {
    let mut quads = Vec::with_capacity(201);
    for row in 0..10u8 {
        for col in 0..20u8 {
            quads.push(Quad {
                rect: [f32::from(col) * 32., f32::from(row) * 18., 32., 18.],
                rgba: [col * 11, row * 21, 85, 255],
            });
        }
    }
    // Cover the final column in both the aligned and row-padded case.
    quads.push(Quad {
        rect: [(width - 1) as f32, 0., 1., HEIGHT as f32],
        rgba: [244, 174, 56, 255],
    });
    quads
}

fn verify(pixels: &[u8], width: u32, expected_hash: u64) {
    assert_eq!(pixels.len(), (width * HEIGHT * 4) as usize);
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (i, &pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let expected = if x == width - 1 {
            [244, 174, 56, 255]
        } else {
            [(x / 32 * 11) as u8, (y / 18 * 21) as u8, 85, 255]
        };
        assert_eq!(pixel, expected, "pixel ({x}, {y})");
        for byte in pixel {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    assert_eq!(hash, expected_hash, "RGBA8 FNV-1a");
}

fn measure(width: u32, hash: u64) -> Result<(), RenderError> {
    let mut renderer = Renderer::new(width, HEIGHT)?;
    let quads = scene(width);
    verify(&renderer.render(&quads)?, width, hash);
    let mut readback = Vec::with_capacity(ROUNDS);
    let mut completion = Vec::with_capacity(ROUNDS);
    for round in 0..WARMUPS + ROUNDS {
        let a_first = round.is_multiple_of(2);
        for include_readback in [a_first, !a_first] {
            // Reset the target outside the timed interval. This leaves the
            // instance bytes resident but detects a draw returning stale pixels.
            let blank = renderer.render(&[])?;
            assert_eq!(blank.len(), (width * HEIGHT * 4) as usize);
            assert!(blank.iter().all(|&byte| byte == 0));
            drop(blank);

            let (elapsed, pixels, samples) = if include_readback {
                let start = Instant::now();
                let pixels = renderer.render(&quads)?;
                (start.elapsed(), pixels, &mut readback)
            } else {
                let deadline = Instant::now() + Duration::from_secs(5);
                let start = Instant::now();
                renderer.draw_until(&quads, deadline)?;
                let elapsed = start.elapsed();
                assert_eq!(renderer.last_upload_bytes(), 0);
                (elapsed, renderer.capture()?, &mut completion)
            };
            assert_eq!(renderer.last_upload_bytes(), 0);
            verify(&pixels, width, hash);
            if round >= WARMUPS {
                samples.push(elapsed.as_nanos());
            }
        }
    }
    println!(
        "adapter={:?} target={width}x{HEIGHT} quads={} upload_bytes=0 rgba8_fnv1a64={hash:016x}",
        renderer.adapter_name(),
        quads.len()
    );
    for (name, samples) in [("A_render", readback), ("B_draw_until", completion)] {
        let mut sorted = samples.clone();
        sorted.sort_unstable();
        let percentile = |p: usize| sorted[(p * ROUNDS).div_ceil(100) - 1];
        println!(
            "{name} p50_ns={} p95_ns={} samples_ns={samples:?}",
            percentile(50),
            percentile(95)
        );
    }
    Ok(())
}

fn main() -> Result<(), RenderError> {
    println!(
        "Synchronous CPU wall ns, nearest rank. A includes readback. B waits for submission completion. Reset, B capture, pixel checks and result drops excluded."
    );
    println!(
        "debug_assertions={} warmup_pairs={WARMUPS} measured_pairs={ROUNDS} order=AB/BA alternating from warmup",
        cfg!(debug_assertions)
    );
    measure(640, 0x16b7_66dc_4161_ac3d)?;
    measure(641, 0x0b47_1a2a_348d_b855)
}
