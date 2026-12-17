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
    scene: Scene,
    pump: Pump<T>,
    input: DesktopInput,
    terrain: Terrain,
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

/// Metadata for this encoded frame only. A host collecting evidence must
/// submit and read back this exact target before retaining any observation.
pub struct Encoded {
    pub number: u64,
    pub sections: Progress,
    pub gpu: Metrics,
    pub animation_bytes: usize,
    pub observation: Option<Observation>,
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
        scene,
        pump,
        terrain,
        input: DesktopInput::new(window),
        frame: 0,
        animation_start: None,
        last_draw: None,
    })
}

impl<T: Read + Write> Viewport<T> {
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
        Ok(())
    }

    pub(crate) fn has_position(&self) -> Result<bool, Error> {
        Ok(self.pump.session(&self.scene)?.pose().is_some())
    }

    pub fn poll(&mut self, now: Instant) -> Result<Step, Error> {
        self.input.poll(&mut self.pump, &mut self.scene, now)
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

    pub fn replace_terrain(&mut self, terrain: Terrain) -> Result<(), Error> {
        self.pump.session(&self.scene)?;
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
        let session = self.pump.session(&self.scene)?;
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
        let observation = if sections.pending == 0
            && gpu.pending == 0
            && gpu.deferred_bytes == 0
            && let Some((pos, actor)) = options.observe
        {
            self.pump
                .session(&self.scene)?
                .observation(&self.scene, pos, actor)
                .ok()
        } else {
            None
        };
        Ok(Some(Encoded {
            number,
            sections,
            gpu,
            animation_bytes,
            observation,
        }))
    }

    /// Consuming the viewport retires all queued input and scene state.
    pub fn close(mut self) -> Result<(), Error> {
        self.pump.close(&mut self.scene)
    }
}
