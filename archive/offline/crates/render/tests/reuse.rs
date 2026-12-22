// SPDX-License-Identifier: GPL-3.0-only
//! Exercise the public compositor across frame boundaries using a real device.

use kestrel_render::{Quad, RenderError, Renderer};

// 260 bytes per row crosses a copy-alignment boundary and leaves padding.
const WIDTH: usize = 65;
const HEIGHT: usize = 4;
const SOLID: Quad = Quad {
    rect: [0., 0., WIDTH as f32, HEIGHT as f32],
    rgba: [35, 120, 215, 255],
};

fn check_frame(bytes: &[u8], expected: impl Fn(usize, usize) -> [u8; 4]) {
    assert_eq!(bytes.len(), WIDTH * HEIGHT * 4);
    for (i, &pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % WIDTH, i / WIDTH);
        assert_eq!(pixel, expected(x, y), "pixel ({x}, {y})");
    }
}

#[test]
fn empty_and_invisible_frames_clear_prior_color() -> Result<(), RenderError> {
    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    let invisible = [
        Quad {
            rect: [-8., 0., 8., 2.],
            ..SOLID
        },
        Quad {
            rect: [65., 0., 1., 4.],
            ..SOLID
        },
        Quad {
            rect: [0., -1., 12., 1.],
            ..SOLID
        },
        Quad {
            rect: [0., 4., 12., 1.],
            ..SOLID
        },
        Quad {
            rect: [30., 1., 0., 3.],
            ..SOLID
        },
        Quad {
            rgba: [255, 255, 255, 0],
            ..SOLID
        },
    ];
    for frame in [&[][..], &invisible[..]] {
        check_frame(&renderer.render(&[SOLID])?, |_, _| SOLID.rgba);
        check_frame(&renderer.render(frame)?, |_, _| [0; 4]);
        check_frame(&renderer.render(frame)?, |_, _| [0; 4]);
    }
    Ok(())
}

#[test]
fn clipped_translucent_frames_do_not_accumulate_or_reuse_tail_instances() -> Result<(), RenderError>
{
    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    let red = Quad {
        rect: [-4., -1., 69., 4.],
        rgba: [255, 0, 0, 128],
    };
    let blue = Quad {
        rect: [63., 2., 8., 5.],
        rgba: [0, 0, 255, 128],
    };
    let first = renderer.render(&[red, blue])?;
    check_frame(&first, |x, y| match (y < 3, x >= 63 && y >= 2) {
        (true, true) => [64, 0, 128, 192],
        (true, false) => [128, 0, 0, 128],
        (false, true) => [0, 0, 128, 128],
        (false, false) => [0; 4],
    });
    for _ in 0..3 {
        assert_eq!(renderer.render(&[red, blue])?, first);
    }
    check_frame(&renderer.render(&[red])?, |_, y| {
        if y < 3 { [128, 0, 0, 128] } else { [0; 4] }
    });
    assert_eq!(renderer.render(&[red, blue])?, first);
    Ok(())
}

#[test]
fn rejected_frame_cannot_leak_a_valid_prefix_or_poison_reuse() -> Result<(), RenderError> {
    let mut renderer = Renderer::new(WIDTH as u32, HEIGHT as u32)?;
    let corner = Quad {
        rect: [64., 3., 1., 1.],
        ..SOLID
    };
    let baseline = renderer.render(&[corner])?;
    check_frame(&baseline, |x, y| {
        if (x, y) == (64, 3) {
            SOLID.rgba
        } else {
            [0; 4]
        }
    });
    for rect in [
        [0., 0., f32::NAN, 1.],
        [1., 2., 1., -1.],
        [f32::MAX, 0., f32::MAX, 1.],
    ] {
        assert_eq!(
            renderer.render(&[SOLID, Quad { rect, ..SOLID }]),
            Err(RenderError::InvalidRect)
        );
        assert_eq!(renderer.render(&[corner])?, baseline);
    }
    assert_eq!(
        renderer.render(&vec![SOLID; 16_385]),
        Err(RenderError::Budget)
    );
    check_frame(&renderer.render(&[])?, |_, _| [0; 4]);
    assert_eq!(renderer.render(&[corner])?, baseline);
    Ok(())
}
