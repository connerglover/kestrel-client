// SPDX-License-Identifier: GPL-3.0-only
//! Verify the completed texture across draw-only and readback calls.

use kestrel_render::{Quad, RenderError, Renderer};
use std::time::{Duration, Instant};

const TOP: Quad = Quad {
    rect: [0.0, 0.0, 2.0, 1.0],
    rgba: [201, 32, 17, 255],
};
const BOTTOM: Quad = Quad {
    rect: [2.0, 1.0, 1.0, 1.0],
    rgba: [41, 53, 219, 255],
};
const SCENE: [Quad; 2] = [TOP, BOTTOM];
// Each row has just 12 useful bytes. Distinct corners expose a flipped or
// padded capture even if the rendered image is otherwise correct.
const EXPECTED: [[u8; 4]; 6] = [TOP.rgba, TOP.rgba, [0; 4], [0; 4], [0; 4], BOTTOM.rgba];

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

#[test]
fn rejected_draws_preserve_last_completion_and_resident_instances() -> Result<(), RenderError> {
    let mut gpu = Renderer::new(3, 2)?;
    let expired = Instant::now() - Duration::from_millis(1);
    assert_eq!(gpu.capture(), Err(RenderError::NoFrame));
    assert_eq!(gpu.draw_until(&SCENE, expired), Err(RenderError::Deadline));
    assert_eq!(gpu.last_upload_bytes(), 0);
    assert_eq!(gpu.capture(), Err(RenderError::NoFrame));

    gpu.draw_until(&SCENE, deadline())?;
    let uploaded = gpu.last_upload_bytes();
    assert!(uploaded > 0);
    assert_eq!(gpu.capture()?, EXPECTED.as_flattened());

    let replacement = Quad {
        rect: [0.0, 0.0, 3.0, 2.0],
        ..BOTTOM
    };
    assert_eq!(
        gpu.draw_until(&[replacement], expired),
        Err(RenderError::Deadline)
    );
    assert_eq!(gpu.last_upload_bytes(), uploaded);
    assert_eq!(gpu.capture()?, EXPECTED.as_flattened());

    let invalid = Quad {
        rect: [0.0, 0.0, f32::NAN, 1.0],
        ..TOP
    };
    assert_eq!(
        gpu.draw_until(&[replacement, invalid], deadline()),
        Err(RenderError::InvalidRect)
    );
    assert_eq!(gpu.last_upload_bytes(), uploaded);
    assert_eq!(gpu.capture()?, EXPECTED.as_flattened());

    // Resubmitting unchanged inputs also detects writes left pending by
    // either rejection that a capture of the old texture would miss.
    gpu.draw_until(&SCENE, deadline())?;
    assert_eq!(gpu.last_upload_bytes(), 0);
    assert_eq!(gpu.capture()?, EXPECTED.as_flattened());
    Ok(())
}

#[test]
fn render_and_draw_share_the_latest_texture_and_upload_cache() -> Result<(), RenderError> {
    let mut gpu = Renderer::new(3, 2)?;
    let blank = [0_u8; 24];
    assert_eq!(gpu.render(&SCENE)?, EXPECTED.as_flattened());
    assert_eq!(gpu.capture()?, EXPECTED.as_flattened());
    gpu.draw_until(&SCENE, deadline())?;
    assert_eq!(gpu.last_upload_bytes(), 0);

    gpu.draw_until(&[], deadline())?;
    assert_eq!(gpu.capture()?, blank);
    assert_eq!(gpu.capture()?, blank);
    assert_eq!(gpu.render(&SCENE)?, EXPECTED.as_flattened());
    assert_eq!(gpu.last_upload_bytes(), 0);

    let swapped = [
        Quad {
            rgba: BOTTOM.rgba,
            ..TOP
        },
        Quad {
            rgba: TOP.rgba,
            ..BOTTOM
        },
    ];
    gpu.draw_until(&swapped, deadline())?;
    assert!(gpu.last_upload_bytes() > 0);
    let changed = gpu.capture()?;
    let expected = [BOTTOM.rgba, BOTTOM.rgba, [0; 4], [0; 4], [0; 4], TOP.rgba];
    assert_eq!(changed, expected.as_flattened());
    assert_eq!(gpu.render(&swapped)?, changed);
    assert_eq!(gpu.last_upload_bytes(), 0);
    assert_eq!(gpu.render(&[])?, blank);
    assert_eq!(gpu.capture()?, blank);
    Ok(())
}
