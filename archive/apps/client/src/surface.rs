//! Presentation to an existing surface owned and configured by the trusted host.

use crate::viewport::{Encoded, Options, Viewport};
use std::{
    io::{Read, Write},
    time::Instant,
};
use wgpu::{CurrentSurfaceTexture, SurfaceTexture};

/// The device, queue and configuration must match the viewport's scene.
/// Supply the latest physical drawable size, including zero when minimized.
/// Serialize drawing and surface reconfiguration on the host.
pub struct Target<'a, 'window> {
    pub surface: &'a wgpu::Surface<'window>,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    WaitingForPosition,
    Occluded,
    TimedOut,
    /// Configure the surface for the current drawable size before retrying.
    Outdated,
    /// Recreate the surface. If the device was lost, recreate its resources.
    Lost,
}

/// Rendering was submitted and presentation scheduled. Reconfigure after
/// this call when the acquired texture was suboptimal.
pub struct Submitted {
    pub encoded: Encoded,
    pub suboptimal: bool,
}

/// The frame was scheduled for presentation, or the host can defer this draw.
pub type Present = Result<Submitted, Skip>;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Viewport(crate::Error),
    /// Surface acquisition reported a validation error to the host's device.
    Validation,
}

enum Acquired {
    Texture(SurfaceTexture, bool),
    Skip(Skip),
}

fn classify(frame: CurrentSurfaceTexture) -> Result<Acquired, Error> {
    let skipped = match frame {
        CurrentSurfaceTexture::Success(texture) => return Ok(Acquired::Texture(texture, false)),
        CurrentSurfaceTexture::Suboptimal(texture) => return Ok(Acquired::Texture(texture, true)),
        CurrentSurfaceTexture::Timeout => Skip::TimedOut,
        CurrentSurfaceTexture::Occluded => Skip::Occluded,
        CurrentSurfaceTexture::Outdated => Skip::Outdated,
        CurrentSurfaceTexture::Lost => Skip::Lost,
        CurrentSurfaceTexture::Validation => return Err(Error::Validation),
    };
    Ok(Acquired::Skip(skipped))
}

impl<T: Read + Write> Viewport<T> {
    /// Submit a new session frame to the current surface texture. The host
    /// supplies the platform notification, such as winit's pre_present_notify,
    /// which runs after submission and just before scheduling presentation.
    pub fn present(
        &mut self,
        target: &Target<'_, '_>,
        now: Instant,
        options: &Options,
        pre_present: impl FnOnce(),
    ) -> Result<Present, Error> {
        self.invalidate_frame();
        if !self.has_position().map_err(Error::Viewport)? {
            return Ok(Err(Skip::WaitingForPosition));
        }
        if target.size.contains(&0) {
            return Ok(Err(Skip::Occluded));
        }
        if target
            .surface
            .get_configuration()
            .is_none_or(|config| [config.width, config.height] != target.size)
        {
            return Ok(Err(Skip::Outdated));
        }

        let (frame, suboptimal) = match classify(target.surface.get_current_texture())? {
            Acquired::Texture(frame, suboptimal) => (frame, suboptimal),
            Acquired::Skip(outcome) => return Ok(Err(outcome)),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = target
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Kestrel play frame"),
            });
        let Some(encoded) = self
            .encode(target.queue, &mut encoder, &view, now, options)
            .map_err(Error::Viewport)?
        else {
            return Ok(Err(Skip::WaitingForPosition));
        };
        target.queue.submit([encoder.finish()]);
        pre_present();
        target.queue.present(frame);
        self.presented(&encoded);
        Ok(Ok(Submitted {
            encoded,
            suboptimal,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_surface_recovery_without_a_window() {
        assert!(matches!(
            classify(CurrentSurfaceTexture::Timeout),
            Ok(Acquired::Skip(Skip::TimedOut))
        ));
        assert!(matches!(
            classify(CurrentSurfaceTexture::Occluded),
            Ok(Acquired::Skip(Skip::Occluded))
        ));
        assert!(matches!(
            classify(CurrentSurfaceTexture::Outdated),
            Ok(Acquired::Skip(Skip::Outdated))
        ));
        assert!(matches!(
            classify(CurrentSurfaceTexture::Lost),
            Ok(Acquired::Skip(Skip::Lost))
        ));
        assert!(matches!(
            classify(CurrentSurfaceTexture::Validation),
            Err(Error::Validation)
        ));
    }
}
