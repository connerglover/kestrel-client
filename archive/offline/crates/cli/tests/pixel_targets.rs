// SPDX-License-Identifier: GPL-3.0-only
//! Compare opaque GPU coverage and pointer candidates to the original logical
//! rectangles, independently of the clipping and snapping implementation.

use kestrel_core::{
    hit::{PixelTargets, Target},
    viewport::Viewport,
};
use kestrel_render::{Quad, RenderError, Renderer};

const WIDTH: u32 = 16;
const HEIGHT: u32 = 8;

fn rgba(id: u64) -> [u8; 4] {
    [u8::try_from(id).unwrap(), 81, 175, 255]
}

fn verify(gpu: &mut Renderer, scale: f32, stack: &[Target]) -> Result<(), RenderError> {
    let view = Viewport::new(WIDTH, HEIGHT, scale).unwrap();
    let targets = PixelTargets::new(view, stack).unwrap();
    let quads: Vec<_> = targets
        .rects()
        .iter()
        .map(|&(id, rect)| Quad {
            rect,
            rgba: rgba(id),
        })
        .collect();
    let pixels = gpu.render(&quads)?;
    assert_eq!(pixels.len(), (WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let center = [x as f32 + 0.5, y as f32 + 0.5];
            let [u, v] = center.map(|p| f64::from(p) / f64::from(scale));
            let covers = |rect: [f32; 4]| {
                let [left, top, width, height] = rect.map(f64::from);
                (left..left + width).contains(&u) && (top..top + height).contains(&v)
            };
            let expected = stack
                .iter()
                .rev()
                .find(|t| covers(t.rect) && covers(t.clip))
                .map(|t| t.id);
            let offset = ((y * WIDTH + x) * 4) as usize;
            assert_eq!(
                pixels[offset..offset + 4],
                expected.map_or([0; 4], rgba),
                "GPU at {center:?}, scale {scale}, stack {stack:?}"
            );
            assert_eq!(
                targets.at(center),
                expected,
                "hit at {center:?}, scale {scale}, stack {stack:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn opaque_targets_agree_with_pixel_centers_across_redraws() -> Result<(), RenderError> {
    let mut gpu = Renderer::new(WIDTH, HEIGHT)?;

    // Without pixel snapping, both right edges map to the identical f32
    // clip coordinate -0.9375 at width 16. Only the wider one covers x=0.5.
    for width in [1.0, 1.0_f32.next_up(), 1.0] {
        let sliver = Target {
            id: 11,
            rect: [-0.5, 0.0, width, 1.0],
            clip: [0.0, 0.0, 16.0, 8.0],
        };
        verify(&mut gpu, 1.0, &[sliver])?;
    }

    let back = Target {
        id: 29,
        rect: [-2.5, -1.0, 10.0, 7.5],
        clip: [-1.0, 0.5, 9.0, 6.5],
    };
    let front = Target {
        id: 7,
        rect: [2.25, 0.25, 11.0, 5.5],
        clip: [3.5, -1.0, 6.5, 5.5],
    };
    let touching = Target {
        id: 42,
        rect: [0.5, 0.0, 2.0, 3.0],
        clip: [2.5, 0.0, 1.5, 3.0],
    };
    for scale in [1.0, 1.25, 1.5, 2.0] {
        verify(&mut gpu, scale, &[back, front, touching])?;
        verify(&mut gpu, scale, &[front, back, touching])?;
    }
    verify(&mut gpu, 1.0, &[])
}
