//! Native Studio shell. Keep input coordinates and render targets in physical pixels.
//! A surface must be gone before creating its replacement for the same HWND.
use crate::{
    Studio,
    paint::{Canvas, Painter},
    profile::{FrameLog, Stages},
};
use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use wgpu::{Backends, CurrentSurfaceTexture as Frame};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn run(studio: Studio, compact: bool) -> Result<()> {
    run_with_frame_log(studio, compact, None)
}

// Keep filesystem work off the frame loop. A winit event also wakes an idle
// or occluded window. Dropping the sender on exit stops the watcher.
fn monitor(
    session: kestrel_runtime::safety::Session,
    notify: impl FnOnce() + Send + 'static,
) -> std::io::Result<std::sync::mpsc::Sender<()>> {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    let (stop, stopped) = channel();
    std::thread::Builder::new()
        .name("lockdown".into())
        .spawn(move || {
            while matches!(
                stopped.recv_timeout(std::time::Duration::from_millis(100)),
                Err(RecvTimeoutError::Timeout)
            ) {
                if session.blocked() {
                    notify();
                    break;
                }
            }
        })?;
    Ok(stop)
}

#[test]
fn monitor_wakes_idle_session_after_a_rapid_release() {
    use kestrel_store::LockdownState;
    let tmp = tempfile::tempdir().unwrap();
    let old = kestrel_runtime::safety::Session::at(tmp.path());
    let (send, recv) = std::sync::mpsc::channel();
    let _monitor = monitor(old, move || send.send(()).unwrap()).unwrap();
    let state = LockdownState::engage(tmp.path()).unwrap();
    LockdownState::release(tmp.path(), state.generation()).unwrap();
    recv.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!kestrel_runtime::safety::Session::at(tmp.path()).blocked());
}

pub fn run_with_frame_log(studio: Studio, compact: bool, log: Option<FrameLog>) -> Result<()> {
    let events = EventLoop::new()?;
    let _monitor = if !studio.locked
        && let Some(session) = studio.safety.clone()
    {
        let proxy = events.create_proxy();
        Some(monitor(session, move || {
            let _ = proxy.send_event(());
        })?)
    } else {
        None
    };
    let mut app = App {
        studio,
        compact,
        log,
        canvas: Canvas::new(),
        gpu: None,
        window: None,
        position: None,
        down: false,
        occluded: false,
        retry: None,
        failures: 0,
        error: None,
    };
    let result = events.run_app(&mut app);
    if let Some(log) = app.log {
        let complete = result.is_ok() && app.error.is_none();
        if let Err(e) = log.finish(complete) {
            if complete {
                return Err(format!("Could not save frame log. {e}").into());
            }
            eprintln!("Could not save frame log. {e}");
        }
    }
    result?;
    match app.error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

struct Graphics {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    painter: Painter,
    lost: Arc<AtomicBool>,
    dirty: bool,
}

impl Graphics {
    fn new(events: &ActiveEventLoop, window: &Arc<Window>) -> Result<Self> {
        // Try the whole pipeline through device creation. A detected adapter alone
        // doesn't guarantee that presentation or device initialization works.
        let mut errors = Vec::new();
        for backend in [Backends::VULKAN, Backends::DX12, Backends::METAL] {
            if !wgpu::Instance::enabled_backend_features().contains(backend) {
                continue;
            }
            match Self::open(events, window, backend) {
                Ok(gpu) => return Ok(gpu),
                Err(e) => errors.push(format!("{backend:?}: {e}")),
            }
        }
        Err(format!("Could not open a graphics device. {}", errors.join(" / ")).into())
    }

    fn open(events: &ActiveEventLoop, window: &Arc<Window>, backend: Backends) -> Result<Self> {
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            events.owned_display_handle(),
        ));
        desc.backends = backend;
        let instance = wgpu::Instance::new(desc);
        let surface = instance.create_surface(Arc::clone(window))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("Incompatible presentation surface")?;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("Studio device"),
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))?;
        let lost = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| signal.store(true, Ordering::Release));
        let painter = Painter::new(&device, &queue, config.format);
        Ok(Self {
            surface,
            config,
            device,
            queue,
            painter,
            lost,
            dirty: true,
        })
    }

    fn acquire(&mut self, window: &Window) -> Result<Frame> {
        if self.lost.load(Ordering::Acquire) {
            return Ok(Frame::Lost);
        }
        if self.dirty {
            // DPI changes can arrive before the platform's final resize. Query
            // the actual physical client rect only when committing a new size.
            let size = window.inner_size();
            if size.width == 0 || size.height == 0 {
                return Ok(Frame::Occluded);
            }
            if size.width.max(size.height) > self.device.limits().max_texture_dimension_2d {
                return Err("The window exceeds this GPU's texture size limit.".into());
            }
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.device, &self.config);
            self.dirty = false;
        }
        Ok(self.surface.get_current_texture())
    }
}

fn submit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    painter: &mut Painter,
    texture: &wgpu::Texture,
    canvas: &Canvas,
) {
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    painter.render(queue, &mut encoder, &view, canvas);
    queue.submit([encoder.finish()]);
}

fn timed_input(log: &mut Option<FrameLog>, dispatch: impl FnOnce()) {
    if let Some(log) = log.as_mut().filter(|l| l.tracks_cpu()) {
        let start = Instant::now();
        dispatch();
        log.input(start, Instant::now());
    } else {
        dispatch();
    }
}

#[test]
#[ignore = "requires an offscreen graphics adapter"]
fn gpu_callback_through_submit_without_a_desktop_surface() {
    use crate::capture::{FORMAT, Offscreen};
    let dir = tempfile::tempdir().unwrap();
    let mut studio = Studio::open_safe_mode(dir.path()).unwrap();
    let path = dir.path().join("local.json");
    let mut log = Some(FrameLog::with_cpu(path.clone()).unwrap());
    let gpu = Offscreen::new().unwrap();
    let (device, queue) = (gpu.device(), gpu.queue());
    let mut painter = Painter::new(device, queue, FORMAT);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("CPU diagnostics test"),
        size: wgpu::Extent3d {
            width: 720,
            height: 480,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    studio.focus(true);
    let mut canvas = Canvas::new();
    for i in 0..8 {
        timed_input(&mut log, || studio.pointer([240. + i as f32, 120.], false));
        timed_input(&mut log, || {
            studio.keyboard(winit::keyboard::KeyCode::KeyW, i % 2 == 0, false, None)
        });
        let acquired = Instant::now();
        canvas.reset(720, 480);
        studio.draw(&mut canvas);
        let drawn = Instant::now();
        submit(device, queue, &mut painter, &texture, &canvas);
        let submitted = Instant::now();
        // No desktop acquisition or present. Set these test spans to zero,
        // and don't include the GPU completion wait in the submission time.
        log.as_mut().unwrap().finish_frame(
            Some(Stages {
                start: acquired,
                acquired,
                drawn,
                submitted,
            }),
            submitted,
        );
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(10)),
            })
            .unwrap();
    }
    log.unwrap().finish(true).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let frames = report["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 8);
    // Allow a headless reader check against a real writer without retaining
    // temp files. This test has synthetic inputs and no display surface.
    println!("Offscreen CPU fixture {report}");
    for frame in frames {
        let ns = |key: &str| frame[key].as_u64().unwrap();
        assert_eq!(ns("inputs"), 2);
        assert_eq!(ns("present_ns"), 0);
        assert_eq!(ns("acquire_ns"), 0);
        assert!(ns("first_input_to_submit_ns") >= ns("last_input_to_submit_ns"));
        assert!(ns("last_input_to_submit_ns") >= ns("draw_ns") + ns("submit_ns"));
        assert!(
            ns("first_input_to_submit_ns") >= ns("handlers_ns") + ns("draw_ns") + ns("submit_ns")
        );
    }
}

struct App {
    compact: bool,
    log: Option<FrameLog>,
    studio: Studio,
    canvas: Canvas,
    gpu: Option<Graphics>,
    window: Option<Arc<Window>>,
    position: Option<[f32; 2]>,
    down: bool,
    occluded: bool,
    retry: Option<Instant>,
    failures: u8,
    error: Option<Box<dyn Error>>,
}

impl App {
    fn fail(&mut self, events: &ActiveEventLoop, error: Box<dyn Error>) {
        self.error = Some(error);
        events.exit();
    }

    fn redraw(&mut self, events: &ActiveEventLoop) -> Result<()> {
        let Some(window) = &self.window else {
            return Ok(());
        };
        if self.occluded || self.retry.is_some_and(|deadline| Instant::now() < deadline) {
            return Ok(());
        }
        if window.is_minimized() == Some(true) {
            if let Some(log) = &mut self.log {
                log.pause();
            }
            self.retry = Some(Instant::now() + Duration::from_millis(250));
            return Ok(());
        }
        if self.gpu.is_none() {
            self.gpu = Some(Graphics::new(events, window)?);
        }
        let Some(gpu) = &mut self.gpu else {
            return Ok(());
        };
        let timing = self.log.as_ref().is_some_and(FrameLog::tracks_cpu);
        let start = timing.then(Instant::now);
        let frame = match gpu.acquire(window)? {
            Frame::Success(frame) => frame,
            Frame::Suboptimal(frame) => {
                // Defer configure until this texture has been presented and dropped.
                gpu.dirty = true;
                frame
            }
            problem @ (Frame::Occluded | Frame::Timeout) => {
                // Keep timeouts as stalls, but never bridge a hidden window.
                if matches!(problem, Frame::Occluded)
                    && let Some(log) = &mut self.log
                {
                    log.pause();
                }
                // Some compositors provide no matching winit visibility event.
                self.retry = Some(Instant::now() + Duration::from_millis(100));
                return Ok(());
            }
            problem @ (Frame::Lost | Frame::Outdated) => {
                self.failures += 1;
                if self.failures > 8 {
                    return Err("Could not recover the presentation surface.".into());
                }
                if matches!(problem, Frame::Lost) {
                    if let Some(log) = &mut self.log {
                        log.pause();
                    }
                    self.gpu = None;
                } else {
                    gpu.dirty = true;
                }
                self.retry =
                    Some(Instant::now() + Duration::from_millis(20 * u64::from(self.failures)));
                return Ok(());
            }
            Frame::Validation => {
                return Err("The GPU rejected the presentation configuration.".into());
            }
        };
        let acquired = timing.then(Instant::now);
        self.failures = 0;
        self.retry = None;
        self.canvas.reset(gpu.config.width, gpu.config.height);
        self.studio.draw(&mut self.canvas);
        let drawn = timing.then(Instant::now);
        submit(
            &gpu.device,
            &gpu.queue,
            &mut gpu.painter,
            &frame.texture,
            &self.canvas,
        );
        let submitted = timing.then(Instant::now);
        window.pre_present_notify();
        gpu.queue.present(frame);
        if let Some(log) = &mut self.log {
            let end = Instant::now();
            let stages = match (start, acquired, drawn, submitted) {
                (Some(start), Some(acquired), Some(drawn), Some(submitted)) => Some(Stages {
                    start,
                    acquired,
                    drawn,
                    submitted,
                }),
                _ => None,
            };
            log.finish_frame(stages, end);
        }
        self.studio.presented();
        Ok(())
    }

    fn focus(&mut self, focused: bool) {
        if let Some(log) = &mut self.log {
            log.discard_inputs();
        }
        if !focused {
            self.down = false;
            self.position = None;
        }
        self.studio.focus(focused);
    }
}

impl ApplicationHandler for App {
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        self.studio.lockdown();
        self.down = false;
        self.position = None;
        if let Some(window) = &self.window {
            window.set_title("Kestrel Studio - Lockdown");
            window.request_redraw();
        }
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title(if self.studio.locked() {
                    "Kestrel Studio - Lockdown"
                } else {
                    "Kestrel Studio"
                })
                .with_inner_size(if self.compact {
                    LogicalSize::new(900., 640.)
                } else {
                    LogicalSize::new(1280., 800.)
                })
                .with_min_inner_size(LogicalSize::new(720.0, 480.0));
            match events.create_window(attributes) {
                Ok(window) => self.window = Some(Arc::new(window)),
                Err(e) => return self.fail(events, e.into()),
            }
        }
        self.occluded = false;
        self.retry = None;
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.focus(false);
        if let Some(log) = &mut self.log {
            log.pause();
        }
        self.occluded = true;
        self.gpu = None;
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(ControlFlow::Wait);
        if self.occluded || events.exiting() {
            return;
        }
        if let Some(deadline) = self.retry
            && deadline > Instant::now()
        {
            events.set_control_flow(ControlFlow::WaitUntil(deadline));
        } else if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_none_or(|w| w.id() != id) || events.exiting() {
            return;
        }
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => events.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.dirty = true;
                }
                self.retry = None;
            }
            WindowEvent::Occluded(hidden) => {
                if let Some(log) = &mut self.log {
                    if hidden {
                        log.pause();
                    } else {
                        log.discard_inputs();
                    }
                }
                self.occluded = hidden;
                self.retry = None;
            }
            WindowEvent::Focused(value) => self.focus(value),
            WindowEvent::ModifiersChanged(value) => self.studio.modifiers_changed(value.state()),
            WindowEvent::CursorMoved { position, .. } => {
                let point = [position.x as f32, position.y as f32];
                self.position = Some(point);
                timed_input(&mut self.log, || self.studio.pointer(point, self.down));
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.down = state.is_pressed();
                if let Some(point) = self.position {
                    timed_input(&mut self.log, || self.studio.pointer(point, self.down));
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => timed_input(&mut self.log, || self.studio.key(&event)),
            WindowEvent::RedrawRequested => {
                if let Err(err) = self.redraw(events) {
                    self.fail(events, err);
                }
            }
            _ => {}
        }
        if self.studio.exit_requested() {
            events.exit();
        }
    }
}
