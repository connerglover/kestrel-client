//! Trusted native host for one authorized session. The caller supplies one
//! window, a graphics device and an event loop. This module never opens a
//! window, acquires the cursor, or sends input on behalf of a plugin.
use crate::{
    Error, Progress,
    desktop::{DesktopInput, KeyStroke},
    online::{self, Account},
    play::Observation,
    terrain::Terrain,
    transport::{Pump, Step},
};
use kestrel_scene::session::{Budget, Frame, Metrics, Scene};
use std::{
    io::{Read, Write},
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};
use winit::{
    event::{DeviceEvent, WindowEvent},
    window::WindowId,
};

pub struct Viewport<T> {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    scene: Scene,
    pump: Pump<T>,
    input: DesktopInput,
    terrain: Terrain,
    resource_revision: u64,
    resources: Option<crate::resource_update::Receiver>,
    frame: u64,
    animation_start: Option<Instant>,
    last_draw: Option<Instant>,
}

/// A presentation budget is independent of the network polling schedule.
pub struct Options {
    pub eye_height: f64,
    pub fov_y: f32,
    pub far: f32,
    pub sections: usize,
    pub upload: Budget,
    /// Optional trusted harness target (block coordinate and actor ID).
    pub observe: Option<([i32; 3], i32)>,
}

impl Options {
    /// Check the lens and eye offset before login. The first draw still
    /// validates the actual position supplied by the server.
    pub(crate) fn validate_camera(&self) -> Result<(), Error> {
        let origin = kestrel_protocol::pose::Pose {
            feet: [0.; 3],
            yaw: 0.,
            pitch: 0.,
        };
        crate::play::Session::camera_for(origin, self.eye_height, self.fov_y, self.far)
            .map(|_| ())
            .ok_or(Error::Coordinates)
    }
}

/// Metadata for this encoded frame only. A host collecting evidence must
/// submit and read back this exact target before retaining any observation.
pub struct Encoded {
    pub number: u64,
    /// Session-local selection, independent of section and entity changes.
    pub resource_revision: u64,
    /// Exact local camera basis for this draw, including an unsampled turn.
    pub pose: kestrel_protocol::pose::Pose,
    pub sections: Progress,
    pub gpu: Metrics,
    pub animation_bytes: usize,
    pub observation: Option<Observation>,
}

/// Owned pixels and metadata from the same submitted command buffer. Never
/// exposed to plugins. Color channels retain the render target's encoding.
pub struct CapturedFrame {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
    pub encoded: Encoded,
}

impl Encoded {
    /// A missing observation on an unsettled draw cannot establish absence.
    pub fn settled(&self) -> bool {
        self.sections.pending == 0 && self.gpu.pending == 0 && self.gpu.deferred_bytes == 0
    }
}

/// Run on a host worker. The account service owns all authorization and
/// deadline checks. Only transfer the completed viewport to the render loop.
pub fn connect<A: Account>(
    window: WindowId,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    terrain: Terrain,
    service: &mut A,
    deadline: Instant,
) -> Result<Viewport<impl Read + Write + use<A>>, Error> {
    connect_until(window, device, format, terrain, service, deadline, None)
}

pub(crate) fn connect_until<A: Account>(
    window: WindowId,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    terrain: Terrain,
    service: &mut A,
    deadline: Instant,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Viewport<impl Read + Write + use<A>>, Error> {
    // A mesh worker finishing a job doesn't free its resident section.
    // Match the view limit so a legal initial burst cannot fill the cache
    // permanently. Scene allocates only for the actual received sections.
    let mut scene = Scene::new(device, format, crate::SECTIONS, *terrain.palette());
    let pump = online::login_until(&mut scene, service, deadline, cancel)?;
    Ok(Viewport {
        device: device.clone(),
        format,
        scene,
        pump,
        terrain,
        resource_revision: 1,
        resources: None,
        input: DesktopInput::new(window),
        frame: 0,
        animation_start: None,
        last_draw: None,
    })
}

impl<T: Read + Write> Viewport<T> {
    /// Bind the trusted supervisor's selection stream to this session.
    /// A retired session cannot accept more work, even while retained for diagnostics.
    pub fn with_resource_updates(mut self, receiver: crate::resource_update::Receiver) -> Self {
        self.resources = self.pump.session(&self.scene).is_ok().then_some(receiver);
        self
    }

    /// Opt in before polling. No observation is recorded by default.
    pub fn begin_trial(&mut self) -> Result<(), Error> {
        self.pump.begin_trial(&self.scene)
    }

    /// Retrieve a completed forward trial or idle session once after a
    /// disconnect or packet-boundary EOF. Errors and interrupted walks
    /// produce no usable observation.
    pub fn take_trial(&mut self) -> Option<crate::trial::Report> {
        self.pump.take_trial()
    }

    /// End a local trial by closing the viewport. Incomplete transfers
    /// invalidate the observation. Server-side leave still needs proof.
    pub fn close_trial(mut self) -> Result<Option<crate::trial::Report>, Error> {
        self.pump.close_trial(&mut self.scene)
    }

    /// A new graphics device needs fresh GPU resources. Reuse the live
    /// CPU snapshots and network stream, never an old device's buffers.
    pub fn rebind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<(), Error> {
        self.pump.session(&self.scene)?;
        self.set_captured(false)?;
        self.scene.rebind(device, queue, format);
        self.device = device.clone();
        self.format = format;
        Ok(())
    }

    pub(crate) fn has_position(&self) -> Result<bool, Error> {
        Ok(self.pump.session(&self.scene)?.pose().is_some())
    }

    pub fn poll(&mut self, now: Instant) -> Result<Step, Error> {
        let step = self.input.poll(&mut self.pump, &mut self.scene, now);
        if matches!(
            step,
            Err(_) | Ok(Step::Eof | Step::Event(crate::play::Event::Disconnect))
        ) {
            self.resources = None;
        }
        step
    }

    pub fn window_event(&mut self, window: WindowId, event: &WindowEvent) -> Result<(), Error> {
        self.input
            .window_event(&mut self.pump, &self.scene, window, event)
    }

    /// Trusted host only. Use this for a decomposed physical event instead
    /// of forwarding the same event twice. Focus and capture still apply.
    pub fn keyboard_event(&mut self, window: WindowId, stroke: KeyStroke) -> Result<(), Error> {
        self.input
            .keyboard_event(&mut self.pump, &self.scene, window, stroke)
    }

    pub fn device_event(&mut self, event: &DeviceEvent) -> Result<(), Error> {
        self.input.device_event(&mut self.pump, &self.scene, event)
    }

    /// Set only after the host has acquired or released play input.
    pub fn set_captured(&mut self, captured: bool) -> Result<(), Error> {
        self.input
            .set_captured(&mut self.pump, &self.scene, captured)
    }

    pub fn is_captured(&self) -> bool {
        self.input.is_captured(&self.scene)
    }

    /// Install a fully decoded selection before the next draw. Terrain slots
    /// are stable, so neither queued geometry nor the world needs rebuilding.
    pub fn replace_terrain(&mut self, terrain: Terrain) -> Result<(), Error> {
        self.pump.session(&self.scene)?;
        self.resource_revision = self.resource_revision.checked_add(1).ok_or(Error::Order)?;
        self.terrain = terrain;
        self.animation_start = None;
        Ok(())
    }

    /// Return None while waiting for a server position, including after
    /// respawn. Do not present an old target during that interval.
    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        now: Instant,
        options: &Options,
    ) -> Result<Option<Encoded>, Error> {
        if self.last_draw.is_some_and(|last| now < last) {
            return Err(Error::Order);
        }
        let Some(pose) = self.pump.display_pose(&self.scene)? else {
            return Ok(None);
        };
        let camera =
            crate::play::Session::camera_for(pose, options.eye_height, options.fov_y, options.far)
                .ok_or(Error::Coordinates)?;
        let number = self.frame.checked_add(1).ok_or(Error::Order)?;
        // No I/O or decoding on this path. Do not consume a selection while
        // waiting for a position or rejecting an invalid draw.
        if let Some(resources) = &mut self.resources
            && let Some(terrain) = resources.try_take()
        {
            self.replace_terrain(terrain)?;
        }
        let session = self.pump.session(&self.scene)?;
        let epoch = self.scene.epoch();
        // Keep deferred snapshots in the reprioritizable view instead of
        // filling a second FIFO behind a blocked GPU. Removals still advance.
        const AHEAD: usize = 16;
        let available = AHEAD.saturating_sub(self.scene.pending_regions());
        let budget = options
            .sections
            .min(available + session.view().dirty.removals());
        let sections = self
            .pump
            .present(&mut self.scene, queue, budget, &self.terrain)?;
        let start = *self.animation_start.get_or_insert(now);
        self.last_draw = Some(now);
        let ticks =
            u64::try_from(now.duration_since(start).as_millis() / 50).map_err(|_| Error::Order)?;
        let animation_bytes = self
            .scene
            .texture_tick(&epoch, queue, ticks)
            .map_err(Error::Presentation)?;
        let view = self.pump.session(&self.scene)?.view();
        let gpu = self
            .scene
            .render_filtered(
                queue,
                encoder,
                Frame {
                    epoch: &epoch,
                    number,
                    target,
                    camera,
                    budget: options.upload,
                },
                |region| view.dirty.current(region),
            )
            .map_err(Error::Presentation)?;
        self.frame = number;
        let mut frame = Encoded {
            number,
            resource_revision: self.resource_revision,
            pose,
            sections,
            gpu,
            animation_bytes,
            observation: None,
        };
        if frame.settled()
            && let Some((pos, actor)) = options.observe
        {
            frame.observation = self
                .pump
                .session(&self.scene)?
                .observation(&self.scene, pos, actor)
                .ok();
        }
        Ok(Some(frame))
    }

    /// Explicit blocking draw for a trusted local harness. Use the queue of
    /// the current device. Never run this on the interactive presentation path.
    /// No desktop, file system or network access. An unfinished frame can be
    /// inspected for upload diagnostics, but cannot prove visibility.
    pub fn capture(
        &mut self,
        queue: &wgpu::Queue,
        size: [u32; 2],
        now: Instant,
        options: &Options,
    ) -> Result<Option<CapturedFrame>, Error> {
        if !self.has_position()? {
            return Ok(None);
        }
        let target = kestrel_scene::readback::Target::new(&self.device, self.format, size)
            .map_err(Error::Readback)?;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let Some(encoded) = self.encode(queue, &mut encoder, target.view(), now, options)? else {
            return Ok(None);
        };
        let rgba = target.read(queue, encoder).map_err(Error::Readback)?;
        Ok(Some(CapturedFrame {
            size,
            rgba,
            encoded,
        }))
    }

    /// Consuming the viewport retires all queued input and scene state.
    pub fn close(mut self) -> Result<(), Error> {
        self.pump.close(&mut self.scene)
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    #[test]
    fn launch_camera_uses_the_renderer_limits_before_a_pose_exists() {
        let options = Options {
            eye_height: 1.62,
            fov_y: 1.,
            far: 128.,
            sections: 8,
            upload: Budget::default(),
            observe: None,
        };
        assert_eq!(options.validate_camera(), Ok(()));
        for (eye_height, fov_y, far) in [
            (f64::NAN, 1., 128.),
            (f64::MAX, 1., 128.),
            (1.62, 0., 128.),
            (1.62, std::f32::consts::PI, 128.),
            (1.62, f32::NAN, 128.),
            (1.62, 1., 0.05),
            (1.62, 1., f32::INFINITY),
        ] {
            let invalid = Options {
                eye_height,
                fov_y,
                far,
                ..options
            };
            assert_eq!(invalid.validate_camera(), Err(Error::Coordinates));
        }
    }
}
