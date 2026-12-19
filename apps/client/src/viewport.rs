//! Trusted native host for one authorized session. The caller supplies one
//! window, a graphics device and an event loop. This module never opens a
//! window, acquires the cursor, or sends input on behalf of a plugin.
use crate::{
    Error, Progress,
    desktop::{DesktopInput, KeyStroke},
    grab::Request,
    online::{self, Account, Cancellation},
    play::{Event, Observation},
    terrain::Terrain,
    transport::{Pump, Step},
};
use kestrel_protocol::pose::Pose;
use kestrel_scene::{
    gpu::Camera,
    session::{Budget, Frame, Metrics, Scene},
};
use std::{
    io::{Read, Write},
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
    presented: Option<Presented>,
}

struct Presented {
    camera: Camera,
    pose: Pose,
    sneaking: bool,
    hand: (Option<u8>, u64),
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
    fn camera_for(&self, pose: Pose, sneaking: bool) -> Result<Camera, Error> {
        // Lower only the rendered eye. Short offsets stop at the feet.
        let mut height = self.eye_height;
        if sneaking {
            height -= height.clamp(0., 0.08);
        }
        crate::play::Session::camera_for(pose, height, self.fov_y, self.far)
            .ok_or(Error::Coordinates)
    }

    /// Check the lens and eye offset before login. The first draw still
    /// validates the actual position supplied by the server.
    pub(crate) fn validate_camera(&self) -> Result<(), Error> {
        let origin = Pose {
            feet: [0.; 3],
            yaw: 0.,
            pitch: 0.,
        };
        self.camera_for(origin, false).map(|_| ())
    }
}

/// Metadata for this encoded frame only. A host collecting evidence must
/// submit and read back this exact target before retaining any observation.
pub struct Encoded {
    pub number: u64,
    /// Session-local selection, independent of section and entity changes.
    pub resource_revision: u64,
    /// Exact local camera basis for this draw, including an unsampled turn.
    pub pose: Pose,
    pub camera: Camera,
    pub sneaking: bool,
    // Never select a replacement stack using an older presentation.
    hand: (Option<u8>, u64),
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
    let selection = service.selection_cancellation();
    connect_until(
        window,
        device,
        format,
        terrain,
        service,
        deadline,
        (Cancellation::default(), selection),
    )
    .map(|(viewport, _)| viewport)
}

pub(crate) fn connect_until<A: Account>(
    window: WindowId,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    terrain: Terrain,
    service: &mut A,
    deadline: Instant,
    (worker, selection): (Cancellation, Cancellation),
) -> Result<(Viewport<impl Read + Write + use<A>>, Instant), Error> {
    // Pin the original selection across GPU setup, login and publication.
    // A replacement account's token cannot authorize this attempt.
    online::check_login(deadline, &worker, &selection).inspect_err(|_| service.abort_login())?;
    // A mesh worker finishing a job doesn't free its resident section.
    // Match the view limit so a legal initial burst cannot fill the cache
    // permanently. Scene allocates only for the actual received sections.
    let mut scene = Scene::new(device, format, crate::SECTIONS, *terrain.palette());
    let (pump, effective_deadline) = online::login_until_with_selection(
        &mut scene,
        service,
        deadline,
        worker.clone(),
        selection.clone(),
    )?;
    Viewport::new(window, device, format, terrain, scene, pump)
        .handoff(effective_deadline, &worker, &selection)
        .inspect_err(|_| service.abort_login())
}

impl Viewport<crate::replay::Playback> {
    pub(crate) fn recording(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        terrain: Terrain,
        stream: crate::replay::Playback,
        origin: Instant,
    ) -> Self {
        let mut scene = Scene::new(device, format, crate::SECTIONS, *terrain.palette());
        let pump = Pump::start(&mut scene, stream, Default::default(), origin);
        let mut view = Self::new(WindowId::dummy(), device, format, terrain, scene, pump);
        view.animation_start = Some(origin);
        view
    }

    pub(crate) fn advance_recording(
        &mut self,
        origin: Instant,
        elapsed: std::time::Duration,
    ) -> Result<(), Error> {
        self.invalidate_frame();
        self.pump.replay_until(&mut self.scene, origin, elapsed)
    }
}

impl<T: Read + Write> Viewport<T> {
    fn new(
        window: WindowId,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        terrain: Terrain,
        scene: Scene,
        pump: Pump<T>,
    ) -> Self {
        Self {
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
            presented: None,
        }
    }

    // Preserve any shorter account grant while the finished viewport waits
    // for the host to collect it from the worker.
    fn handoff(
        self,
        deadline: Instant,
        worker: &Cancellation,
        selection: &Cancellation,
    ) -> Result<(Self, Instant), Error> {
        if let Err(error) = online::check_login(deadline, worker, selection) {
            self.close()?;
            return Err(error);
        }
        Ok((self, deadline))
    }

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

    /// Independent of render completion. Checks local control, position
    /// and support for the flat-ground trial.
    pub fn readiness(&self) -> Result<crate::play::Readiness, Error> {
        Ok(self.pump.session(&self.scene)?.readiness())
    }

    pub fn abilities(&self) -> Result<Option<kestrel_protocol::abilities::Abilities>, Error> {
        Ok(self.pump.session(&self.scene)?.abilities())
    }

    pub fn game_mode(&self) -> Result<Option<u8>, Error> {
        Ok(self.pump.session(&self.scene)?.game_mode())
    }

    pub fn camera_target(&self) -> Result<Option<i32>, Error> {
        Ok(self.pump.session(&self.scene)?.camera_target())
    }

    pub fn vehicle(&self) -> Result<Option<i32>, Error> {
        Ok(self.pump.session(&self.scene)?.vehicle())
    }

    pub fn sleeping(&self) -> Result<bool, Error> {
        Ok(self.pump.session(&self.scene)?.sleeping())
    }

    /// Zero-based slot from the server or a fully flushed local change.
    /// A local flush alone cannot confirm server acceptance.
    pub fn selected_slot(&self) -> Result<Option<u8>, Error> {
        Ok(self.pump.session(&self.scene)?.selected_slot())
    }

    /// Read-only stacks in number-key order. Both unknown and empty slots
    /// appear as None. Never grants inventory actions.
    pub fn hotbar(&self) -> Result<[Option<kestrel_protocol::inventory::Stack>; 9], Error> {
        Ok(self.pump.session(&self.scene)?.hotbar())
    }

    pub fn poll(&mut self, now: Instant) -> Result<Step, Error> {
        let step = self.input.poll(&mut self.pump, &mut self.scene, now);
        match step {
            Err(_) | Ok(Step::Eof | Step::Event(Event::Disconnect)) => {
                self.resources = None;
                self.invalidate_frame();
            }
            // Even an unchanged pose can now face different geometry.
            Ok(Step::Event(
                Event::Join(_)
                | Event::Correction
                | Event::Respawn
                | Event::Impulse
                | Event::Terrain
                | Event::Object
                | Event::Vitals
                | Event::Camera
                | Event::Abilities
                | Event::GameMode
                | Event::Sleeping
                | Event::Riding,
            )) => self.invalidate_frame(),
            _ => {}
        }
        step
    }

    pub fn window_event(&mut self, window: WindowId, event: &WindowEvent) -> Result<(), Error> {
        self.host_window_event(window, event).map(|_| ())
    }

    /// Return unconsumed pointer requests to the owner of the OS grab.
    pub(crate) fn host_window_event(
        &mut self,
        window: WindowId,
        event: &WindowEvent,
    ) -> Result<Option<Request>, Error> {
        // Consume the physical edge even when the scene is stale. Rendering
        // a fresh frame while the button is down must never trigger a click.
        let request = self.input.request(window, event);
        let secondary = self.input.secondary(&self.scene, window, event);
        self.input
            .window_event(&mut self.pump, &self.scene, window, event)?;
        if !self.is_captured() {
            self.invalidate_frame();
        } else if let Some(held) = secondary {
            // A turn or scene update may prevent starting item use, but it
            // must never swallow the release of an already held item.
            if !held {
                self.pump.end_use(&self.scene)?;
            } else if let Some(camera) = self.current_camera()?
                && self.presented.as_ref().map(|f| f.hand) == Some(self.current_hand()?)
            {
                self.pump.use_at(&self.scene, camera, Instant::now())?;
            }
        } else if request == Some(Request::Primary) {
            if let Some(camera) = self.current_camera()? {
                self.pump.primary(&self.scene, camera, Instant::now())?;
            }
            return Ok(None);
        }
        Ok(request)
    }

    fn current_hand(&self) -> Result<(Option<u8>, u64), Error> {
        let session = self.pump.session(&self.scene)?;
        Ok((session.selected_slot(), session.held_revision()))
    }

    fn current_camera(&self) -> Result<Option<Camera>, Error> {
        if let Some(frame) = &self.presented
            && self.pump.display_pose(&self.scene)? == Some(frame.pose)
            && self.pump.sneaking(&self.scene)? == frame.sneaking
        {
            return Ok(Some(frame.camera));
        }
        Ok(None)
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
        if !captured {
            self.invalidate_frame();
        }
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
        self.invalidate_frame();
        self.terrain = terrain;
        self.animation_start = None;
        Ok(())
    }

    pub(crate) fn invalidate_frame(&mut self) {
        self.presented = None;
    }

    /// Called only after submitting to the surface or reading back pixels.
    /// An encoded command buffer alone does not establish visibility.
    pub(crate) fn presented(&mut self, frame: &Encoded) {
        self.presented = (self.is_captured() && frame.settled()).then_some(Presented {
            camera: frame.camera,
            pose: frame.pose,
            sneaking: frame.sneaking,
            hand: frame.hand,
        });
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
        self.invalidate_frame();
        if self.last_draw.is_some_and(|last| now < last) {
            return Err(Error::Order);
        }
        let Some(pose) = self.pump.display_pose(&self.scene)? else {
            return Ok(None);
        };
        let sneaking = self.pump.sneaking(&self.scene)?;
        let camera = options.camera_for(pose, sneaking)?;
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
        self.scene
            .set_daylight(&epoch, session.daylight(now))
            .map_err(Error::Presentation)?;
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
            .render_streaming(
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
                view.dirty.pending_geometry(),
            )
            .map_err(Error::Presentation)?;
        self.frame = number;
        let mut frame = Encoded {
            number,
            resource_revision: self.resource_revision,
            hand: self.current_hand()?,
            pose,
            camera,
            sneaking,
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
        self.invalidate_frame();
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
        self.presented(&encoded);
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
mod handoff_tests {
    use super::*;
    use crate::resource_update::{self, Rejected};
    use kestrel_studio::capture::{FORMAT, Offscreen};
    use std::{
        cell::Cell,
        io::{self, Cursor, ErrorKind},
        net::{SocketAddr, TcpStream},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };

    struct HotbarPeer<'a> {
        source: Cursor<Vec<u8>>,
        sent: &'a mut Vec<u8>,
    }

    impl Read for HotbarPeer<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match self.source.read(buf)? {
                0 => Err(ErrorKind::WouldBlock.into()),
                n => Ok(n),
            }
        }
    }

    impl Write for HotbarPeer<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.sent.write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn settle(view: &mut Viewport<HotbarPeer<'_>>, now: Instant) {
        for _ in 0..32 {
            if view.poll(now).unwrap() == Step::Pending {
                return;
            }
        }
        panic!("viewport did not settle");
    }

    fn hotbar_view(window: WindowId, now: Instant, sent: &mut Vec<u8>) -> Viewport<HotbarPeer<'_>> {
        // Join, correction and a full column with stone under the current feet.
        let mut bytes = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".to_vec();
        bytes.extend([34, 8]);
        for coord in [8.5_f64, 4., 8.5] {
            bytes.extend(coord.to_be_bytes());
        }
        bytes.extend([0; 9]);
        let mut column = vec![0x26, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        let mut section = [0; 12_288 + 256];
        section[2 * (3 * 256 + 8 * 16 + 8)] = 16;
        column.extend(section);
        bytes.extend([column.len() as u8 | 128, (column.len() >> 7) as u8]);
        bytes.extend(column);
        bytes.extend([2, 0x09, 0]); // Server selects slot zero.
        let peer = HotbarPeer {
            source: Cursor::new(bytes),
            sent,
        };
        let gpu = Offscreen::rgba8(true).unwrap();
        let terrain = Terrain::load(None, &[]).unwrap();
        let mut scene = Scene::new(gpu.device(), FORMAT, 32, *terrain.palette());
        let pump = Pump::start(&mut scene, peer, Default::default(), now);
        let mut view = Viewport::new(window, gpu.device(), FORMAT, terrain, scene, pump);
        settle(&mut view, now);
        assert_eq!(view.readiness(), Ok(crate::play::Readiness::Ready));
        assert_eq!(view.selected_slot(), Ok(Some(0)));
        view
    }

    fn assert_hotbar_writes(sent: &[u8], selections: &[u8]) {
        // One Client Settings frame, the correction acknowledgement, then
        // only the selections made while this window had capture.
        let mut expected = b"\x0b\x15\x05en_US\x06\x02\x00\x00".to_vec();
        expected.extend([34, 6]);
        for coord in [8.5_f64, 4., 8.5] {
            expected.extend(coord.to_be_bytes());
        }
        expected.extend([0; 9]);
        expected.extend_from_slice(selections);
        assert_eq!(sent, expected);
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_primary_host_requires_a_fresh_press_after_releasing_capture() {
        use winit::{
            dpi::PhysicalSize,
            event::{DeviceId, ElementState, MouseButton},
        };
        let window = WindowId::dummy();
        let mut sent = Vec::new();
        let now = Instant::now();
        let mut view = hotbar_view(window, now, &mut sent);
        let left = |state| WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            button: MouseButton::Left,
            state,
        };
        let press = left(ElementState::Pressed);
        let release = left(ElementState::Released);
        view.window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        for interrupt in [
            WindowEvent::Focused(false),
            WindowEvent::Occluded(true),
            WindowEvent::Resized(PhysicalSize::new(900, 600)),
        ] {
            assert_eq!(
                view.host_window_event(window, &press),
                Ok(Some(Request::Primary))
            );
            view.set_captured(true).unwrap();
            assert!(view.is_captured());
            view.window_event(window, &interrupt).unwrap();
            assert!(!view.is_captured());
            view.window_event(window, &WindowEvent::Occluded(false))
                .unwrap();
            view.window_event(window, &WindowEvent::Focused(true))
                .unwrap();
            assert_eq!(view.host_window_event(window, &press), Ok(None));
            assert_eq!(view.host_window_event(window, &release), Ok(None));
        }
        settle(&mut view, now);
        view.close().unwrap();
        assert_hotbar_writes(&sent, &[]);
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_hotbar_requires_fresh_capture_on_the_play_window() {
        use winit::{
            dpi::PhysicalSize,
            event::ElementState,
            keyboard::{KeyCode, PhysicalKey},
        };

        let now = Instant::now();
        let window = WindowId::dummy();
        let other = WindowId::from(u64::from(window) ^ 1);
        let mut sent = Vec::new();
        let mut view = hotbar_view(window, now, &mut sent);
        let press = |key| KeyStroke {
            physical_key: PhysicalKey::Code(key),
            state: ElementState::Pressed,
            repeat: false,
            synthetic: false,
        };
        let ignored = press(KeyCode::Digit2);
        view.keyboard_event(window, ignored).unwrap();
        view.window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        view.keyboard_event(window, ignored).unwrap();
        for release in [
            WindowEvent::Occluded(true),
            WindowEvent::Resized(PhysicalSize::new(900, 600)),
            WindowEvent::Focused(false),
        ] {
            view.set_captured(true).unwrap();
            view.window_event(other, &release).unwrap();
            assert!(view.is_captured());
            view.keyboard_event(other, ignored).unwrap();
            settle(&mut view, now);
            // Withdraw a legitimate choice before the next poll. Neither
            // visibility nor focus alone should make it eligible again.
            view.keyboard_event(window, ignored).unwrap();
            view.window_event(window, &release).unwrap();
            assert!(!view.is_captured());
            view.window_event(window, &WindowEvent::Occluded(false))
                .unwrap();
            view.window_event(window, &WindowEvent::Focused(true))
                .unwrap();
            view.keyboard_event(window, ignored).unwrap();
            settle(&mut view, now);
            assert_eq!(view.selected_slot(), Ok(Some(0)));
        }
        view.set_captured(true).unwrap();
        view.keyboard_event(window, press(KeyCode::Digit9)).unwrap();
        settle(&mut view, now);
        view.close().unwrap();
        assert_hotbar_writes(&sent, &[3, 9, 0, 8]);
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_hotbar_wheel_accumulates_only_in_the_current_capture() {
        use winit::{
            dpi::{PhysicalPosition, PhysicalSize},
            event::{DeviceId, MouseScrollDelta, TouchPhase},
        };
        let wheel = |delta| WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta,
            phase: TouchPhase::Moved,
        };
        let half_line = wheel(MouseScrollDelta::LineDelta(0., 0.5));
        let pixels = |y| wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0., y)));
        let now = Instant::now();
        let window = WindowId::dummy();
        let other = WindowId::from(u64::from(window) ^ 1);
        let mut sent = Vec::new();
        let mut view = hotbar_view(window, now, &mut sent);
        let check = |view: &mut Viewport<HotbarPeer<'_>>, slot| {
            settle(view, now);
            assert_eq!(view.selected_slot(), Ok(Some(slot)));
        };

        // A half step cannot carry across focus loss. Regaining focus alone
        // must not restore input, even for a complete wheel step.
        view.window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        view.set_captured(true).unwrap();
        view.window_event(window, &half_line).unwrap();
        view.window_event(window, &WindowEvent::Focused(false))
            .unwrap();
        assert!(!view.is_captured());
        view.window_event(window, &WindowEvent::Focused(true))
            .unwrap();
        let full = MouseScrollDelta::LineDelta(0., 1.);
        view.window_event(window, &wheel(full)).unwrap();
        check(&mut view, 0);

        view.set_captured(true).unwrap();
        view.window_event(window, &half_line).unwrap();
        // A second window and raw device reports must neither count as
        // additional ticks nor clear the captured half step.
        view.window_event(other, &half_line).unwrap();
        view.device_event(&DeviceEvent::MouseWheel { delta: full })
            .unwrap();
        check(&mut view, 0);
        view.window_event(window, &half_line).unwrap();
        check(&mut view, 8);

        // Resize interrupts a trackpad gesture. Only the 40 pixels after
        // recapturing may wrap the selection back to zero.
        view.window_event(window, &pixels(-30.)).unwrap();
        view.window_event(window, &WindowEvent::Resized(PhysicalSize::new(800, 600)))
            .unwrap();
        assert!(!view.is_captured());
        view.set_captured(true).unwrap();
        view.window_event(window, &pixels(-10.)).unwrap();
        check(&mut view, 8);
        view.window_event(window, &pixels(-30.)).unwrap();
        check(&mut view, 0);
        view.close().unwrap();
        assert_hotbar_writes(&sent, &[3, 9, 0, 8, 3, 9, 0, 0]);
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_direct_connect_keeps_the_selection_seen_before_scene_setup() {
        struct Switching {
            selected: Arc<AtomicBool>,
            snapshots: Cell<usize>,
            aborts: usize,
        }

        impl Account for Switching {
            type Channel = TcpStream;
            fn selection_cancellation(&self) -> Cancellation {
                self.snapshots.set(self.snapshots.get() + 1);
                Cancellation::from_flag(self.selected.clone())
            }
            fn set_cancellation(&mut self, _: Cancellation) {
                self.selected.store(true, Ordering::Release);
                self.selected = Arc::new(AtomicBool::new(false));
            }
            fn abort_login(&mut self) {
                self.aborts += 1;
            }
            fn authorize(&mut self, _: Instant) -> Result<online::Player, Error> {
                panic!("replaced account reached authorization")
            }
            fn open(&mut self, _: SocketAddr, _: Instant) -> Result<TcpStream, Error> {
                unreachable!()
            }
            fn join(&mut self, _: &online::Player, _: &str, _: Instant) -> Result<(), Error> {
                unreachable!()
            }
        }

        let gpu = Offscreen::rgba8(true).unwrap();
        let mut service = Switching {
            selected: Arc::new(AtomicBool::new(false)),
            snapshots: Cell::new(0),
            aborts: 0,
        };
        let result = connect(
            WindowId::dummy(),
            gpu.device(),
            FORMAT,
            Terrain::load(None, &[]).unwrap(),
            &mut service,
            Instant::now() + Duration::from_secs(10),
        );
        assert_eq!(result.err(), Some(Error::Closed));
        assert_eq!((service.snapshots.get(), service.aborts), (1, 1));
    }

    #[test]
    #[ignore = "requires wgpu"]
    fn gpu_late_login_cancellation_retires_the_assembled_viewport() {
        let gpu = Offscreen::rgba8(true).unwrap();
        for (stop_worker, revoke_selection, expired, expected) in [
            (true, false, false, Some(Error::Closed)),
            (false, true, false, Some(Error::Closed)),
            (false, false, true, Some(Error::Timeout)),
            (false, false, false, None),
        ] {
            let worker = Arc::new(AtomicBool::new(false));
            let selected = Arc::new(AtomicBool::new(false));
            let worker_token = Cancellation::from_flag(worker.clone());
            let selection = Cancellation::from_flag(selected.clone());
            let terrain = Terrain::load(None, &[]).unwrap();
            let mut scene = Scene::new(gpu.device(), FORMAT, 1, *terrain.palette());
            let pump = Pump::start(
                &mut scene,
                Cursor::new(Vec::<u8>::new()),
                Default::default(),
                Instant::now(),
            );
            let (sender, updates) = resource_update::channel();
            let view = Viewport::new(
                WindowId::dummy(),
                gpu.device(),
                FORMAT,
                terrain,
                scene,
                pump,
            )
            .with_resource_updates(updates);
            let ticket = sender.begin().unwrap();
            // Change the exact tokens captured before setup, only after the
            // stream and graphics resources exist. No timing race is needed.
            worker.store(stop_worker, Ordering::Release);
            selected.store(revoke_selection, Ordering::Release);
            let deadline = Instant::now()
                + if expired {
                    Duration::ZERO
                } else {
                    Duration::from_secs(10)
                };
            let result = view.handoff(deadline, &worker_token, &selection);
            if let Some(error) = expected {
                assert_eq!(result.err(), Some(error));
            } else {
                let (view, delivered_deadline) = result.unwrap();
                assert_eq!(delivered_deadline, deadline);
                assert_eq!(ticket.check_current(), Ok(()));
                view.close().unwrap();
            }
            assert_eq!(ticket.check_current(), Err(Rejected::Closed));
        }
    }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    fn camera_options() -> Options {
        Options {
            eye_height: 1.62,
            fov_y: 1.,
            far: 128.,
            sections: 8,
            upload: Budget::default(),
            observe: None,
        }
    }

    #[test]
    fn sneak_lowers_the_eye_without_moving_the_feet_or_accumulating_offset() {
        let pose = Pose {
            feet: [-8.5, 4., 1.25],
            yaw: 35.,
            pitch: -9.,
        };
        let mut options = camera_options();
        let standing = options.camera_for(pose, false).unwrap();
        assert_eq!(standing.eye, [-8.5, 5.62, 1.25]);
        for _ in 0..2 {
            let lowered = options.camera_for(pose, true).unwrap();
            assert_eq!(lowered.eye, [-8.5, 5.54, 1.25]);
            assert_eq!((lowered.yaw, lowered.pitch), (standing.yaw, standing.pitch));
        }
        assert_eq!(options.camera_for(pose, false).unwrap().eye, standing.eye);
        for height in [0., 0.03, 0.08] {
            options.eye_height = height;
            assert_eq!(options.camera_for(pose, true).unwrap().eye, pose.feet);
        }
        options.eye_height = f64::NAN;
        assert!(matches!(
            options.camera_for(pose, true),
            Err(Error::Coordinates)
        ));
    }

    #[test]
    fn launch_camera_uses_the_renderer_limits_before_a_pose_exists() {
        let options = camera_options();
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
