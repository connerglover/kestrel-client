//! The native window: input, presentation and processes.
use crate::{
    desk::{Ask, Desk},
    library::{After, Result},
    themes,
};
use kestrel_interface::{
    gpu::Renderer,
    ui::{Grab, Pointer, Press},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{CursorIcon, ResizeDirection, Window, WindowId},
};

enum Event {
    Picked(PathBuf),
    Finished(Option<i32>),
    Progress(u8),
    Got(Result<kestrel_stock::Game>),
    ThemeEdited,
}

struct Graphics {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    clear: bool,
}

/// Windows blurs the desktop behind the window from Windows 11 22H2 on.
fn can_blur() -> bool {
    #[cfg(windows)]
    return windows_version::OsVersion::current().build >= 22621;
    #[cfg(not(windows))]
    false
}

impl Graphics {
    fn open(events: &ActiveEventLoop, window: &Arc<Window>) -> Result<Self> {
        let mut errors = Vec::new();
        // DirectComposition on DX12 is what allows a see-through window on Windows.
        for backend in [
            wgpu::Backends::DX12,
            wgpu::Backends::VULKAN,
            wgpu::Backends::METAL,
        ] {
            if wgpu::Instance::enabled_backend_features().contains(backend) {
                match Self::on(backend, events, window) {
                    Ok(gpu) => return Ok(gpu),
                    Err(e) => errors.push(format!("{backend:?}: {e}")),
                }
            }
        }
        let errors = errors.join(" / ");
        Err(format!("Could not open a graphics device. {errors}"))
    }
    fn on(backend: wgpu::Backends, events: &ActiveEventLoop, window: &Arc<Window>) -> Result<Self> {
        let text = |e: &dyn std::fmt::Display| e.to_string();
        let handle = Box::new(events.owned_display_handle());
        let mut options = wgpu::InstanceDescriptor::new_with_display_handle(handle);
        options.backends = backend;
        options.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(options);
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| text(&e))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|e| text(&e))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("launcher"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| text(&e))?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("This window cannot be drawn to.")?;
        let able = surface.get_capabilities(&adapter);
        if let Some(plain) = able.formats.iter().find(|f| {
            use wgpu::TextureFormat as F;
            matches!(f, F::Bgra8Unorm | F::Rgba8Unorm)
        }) {
            config.format = *plain;
        }
        let clear = able
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied);
        if clear {
            config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        let renderer = Renderer::new(&device, &queue, config.format);
        Ok(Self {
            surface,
            config,
            device,
            queue,
            renderer,
            clear,
        })
    }
}

struct App {
    desk: Desk,
    events: EventLoopProxy<Event>,
    watched: Arc<Mutex<Option<PathBuf>>>,
    window: Option<Arc<Window>>,
    gpu: Option<Graphics>,
    start: Instant,
    pointer: Option<[f32; 2]>,
    edge: Option<ResizeDirection>,
    pressed: Option<Instant>,
    swiped: Option<Instant>,
    keys: ModifiersState,
    clipboard: Option<arboard::Clipboard>,
    failures: u32,
    error: Option<String>,
}

pub fn run(desk: Desk) -> Result<()> {
    let events = EventLoop::<Event>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    events.set_control_flow(ControlFlow::Wait);
    let watched = Arc::new(Mutex::new(None));
    watch(watched.clone(), events.create_proxy());
    let mut app = App {
        desk,
        events: events.create_proxy(),
        watched,
        window: None,
        gpu: None,
        start: Instant::now(),
        pointer: None,
        edge: None,
        pressed: None,
        swiped: None,
        keys: ModifiersState::empty(),
        clipboard: None,
        failures: 0,
        error: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

/// Report edits to a personal theme so they show while its author works.
fn watch(folder: Arc<Mutex<Option<PathBuf>>>, events: EventLoopProxy<Event>) {
    thread::spawn(move || {
        let mut last = None;
        loop {
            thread::sleep(Duration::from_millis(400));
            let Ok(path) = folder.lock().map(|p| p.clone()) else {
                return;
            };
            let now = path.map(|p| (themes::stamp(&p), p));
            let same_theme = matches!((&last, &now), (Some((_, a)), Some((_, b))) if a == b);
            if same_theme && last != now && events.send_event(Event::ThemeEdited).is_err() {
                return;
            }
            last = now;
        }
    });
}

fn open_path(path: &std::path::Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}

impl App {
    fn scale(&self) -> f32 {
        self.window.as_ref().map_or(1., |w| w.scale_factor() as f32)
    }

    fn redraw(&mut self) -> Result<()> {
        let dpi = self.scale();
        let (Some(window), Some(gpu)) = (&self.window, &mut self.gpu) else {
            return Ok(());
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if [gpu.config.width, gpu.config.height] != [size.width, size.height] {
            (gpu.config.width, gpu.config.height) = (size.width, size.height);
            gpu.surface.configure(&gpu.device, &gpu.config);
        }
        let maximized = window.is_maximized();
        if maximized != self.desk.maximized {
            self.desk.maximized = maximized;
            self.desk.refresh();
        }
        let logical = [size.width as f32 / dpi, size.height as f32 / dpi];
        let now = self.start.elapsed().as_secs_f64();
        self.desk.ui.update(now, logical);
        use wgpu::CurrentSurfaceTexture as Frame;
        match gpu.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let size = [size.width, size.height];
                gpu.renderer.draw(&mut self.desk.ui, dpi, size, &view);
                window.pre_present_notify();
                gpu.queue.present(frame);
                self.failures = 0;
                if self.desk.ui.moving() {
                    window.request_redraw();
                }
            }
            Frame::Occluded => {}
            _ => {
                // Set the surface up again. Give up if it keeps failing.
                self.failures += 1;
                if self.failures > 20 {
                    return Err("The graphics device stopped responding.".into());
                }
                gpu.surface.configure(&gpu.device, &gpu.config);
                window.request_redraw();
            }
        }
        if let Some(window) = &self.window {
            window.set_ime_allowed(self.desk.ui.typing());
        }
        self.point();
        Ok(())
    }

    fn point(&self) {
        let Some(window) = &self.window else { return };
        window.set_cursor(match (self.edge, self.desk.ui.cursor()) {
            (Some(edge), _) => CursorIcon::from(edge),
            (None, Pointer::Hand) => CursorIcon::Pointer,
            (None, Pointer::Text) => CursorIcon::Text,
            (None, Pointer::Default) => CursorIcon::Default,
        });
    }

    /// Which window edge the pointer is on. The window has no system frame.
    fn edge_at(&self, [x, y]: [f32; 2]) -> Option<ResizeDirection> {
        use ResizeDirection as R;
        let window = self.window.as_ref()?;
        if window.is_maximized() {
            return None;
        }
        let size = window.inner_size().to_logical::<f32>(window.scale_factor());
        let near = 5.;
        let (left, right) = (x < near, x >= size.width - near);
        let (top, bottom) = (y < near, y >= size.height - near);
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => R::NorthWest,
            (_, true, true, _) => R::NorthEast,
            (true, _, _, true) => R::SouthWest,
            (_, true, _, true) => R::SouthEast,
            (true, ..) => R::West,
            (_, true, ..) => R::East,
            (_, _, true, _) => R::North,
            (_, _, _, true) => R::South,
            _ => return None,
        })
    }

    /// Apply the look a theme asks the window for.
    fn dress(&mut self) {
        let Some(window) = &self.window else { return };
        let blur =
            self.desk.window.blur && can_blur() && self.gpu.as_ref().is_some_and(|g| g.clear);
        self.desk.blur = blur;
        self.desk.refresh();
        let [w, h] = self.desk.window.least;
        window.set_min_inner_size(Some(LogicalSize::new(w, h)));
        window.set_theme(Some(if self.desk.library.saved.light {
            winit::window::Theme::Light
        } else {
            winit::window::Theme::Dark
        }));
        #[cfg(windows)]
        {
            use winit::platform::windows::{BackdropType, WindowExtWindows};
            window.set_system_backdrop(if blur {
                BackdropType::TransientWindow
            } else {
                BackdropType::None
            });
        }
        if let Ok(mut folder) = self.watched.lock() {
            *folder = themes::location(&self.desk.library.root, &self.desk.theme);
        }
        window.request_redraw();
    }

    fn work(&mut self, events: &ActiveEventLoop) {
        let light = self.desk.library.saved.light;
        for ask in self.desk.work() {
            let Some(window) = self.window.clone() else {
                return;
            };
            match ask {
                Ask::Minimize => window.set_minimized(true),
                Ask::Maximize => window.set_maximized(!window.is_maximized()),
                Ask::Close => events.exit(),
                Ask::NewTheme => {
                    if let Some(gpu) = &mut self.gpu {
                        gpu.renderer.reset();
                    }
                    self.desk.ui.pointer_moved(self.pointer);
                    self.dress();
                }
                Ask::Open(path) => {
                    if let Err(e) = open_path(&path) {
                        self.desk.notice = format!("Could not open {}. {e}", path.display());
                        self.desk.refresh();
                    }
                }
                Ask::PickBuild => {
                    let mut dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose a game build");
                    if cfg!(windows) {
                        dialog = dialog.add_filter("Programs", &["exe"]);
                    }
                    let picked = dialog.pick_file();
                    let events = self.events.clone();
                    thread::spawn(move || {
                        if let Some(file) = pollster::block_on(picked) {
                            let _ = events.send_event(Event::Picked(file.path().into()));
                        }
                    });
                }
                Ask::Started => self.started(events, &window),
                Ask::Get(folder) => self.get(folder),
            }
        }
        if light != self.desk.library.saved.light {
            self.dress();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn get(&self, folder: PathBuf) {
        let events = self.events.clone();
        thread::spawn(move || {
            let shown = Mutex::new((0, events.clone()));
            let game = kestrel_stock::install(&folder, &|p| {
                let percent = (p.done * 100 / p.total.max(1)).min(100) as u8;
                if let Ok(mut shown) = shown.lock()
                    && percent > shown.0
                {
                    shown.0 = percent;
                    let _ = shown.1.send_event(Event::Progress(percent));
                }
            });
            let _ = events.send_event(Event::Got(game));
        });
    }

    fn started(&mut self, events: &ActiveEventLoop, window: &Window) {
        match self.desk.library.saved.after {
            // The game keeps running by itself.
            After::Close => return events.exit(),
            After::Hide => window.set_visible(false),
            After::Stay => {}
        }
        let child = self.desk.running.as_mut().and_then(|r| r.child.take());
        let Some(mut child) = child else { return };
        let events = self.events.clone();
        thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            let _ = events.send_event(Event::Finished(code));
        });
    }

    fn key(&mut self, key: &Key, text: Option<&str>) {
        let ctrl = if cfg!(target_os = "macos") {
            self.keys.super_key()
        } else {
            self.keys.control_key()
        };
        let shift = self.keys.shift_key();
        let alt = self.keys.alt_key();
        // Always works, so no theme can lock anyone out.
        if ctrl && shift && *key == Key::Named(NamedKey::Backspace) {
            if let Err(e) = self.desk.use_theme(themes::DEFAULT) {
                self.desk.notice = e;
            }
            if let Some(gpu) = &mut self.gpu {
                gpu.renderer.reset();
            }
            self.dress();
            return;
        }
        let ui = &mut self.desk.ui;
        let name = match key {
            Key::Character(c) => c.to_lowercase(),
            Key::Named(NamedKey::Escape) => "escape".into(),
            Key::Named(k) => format!("{k:?}").to_lowercase(),
            _ => String::new(),
        };
        if ctrl && !alt && ui.typing() {
            match &*name {
                "a" => return ui.press(Press::SelectAll),
                "c" | "x" => {
                    if let Some(text) = ui.selected_text() {
                        self.clipboard = self
                            .clipboard
                            .take()
                            .or_else(|| arboard::Clipboard::new().ok());
                        let copied = self
                            .clipboard
                            .as_mut()
                            .is_some_and(|c| c.set_text(text).is_ok());
                        if copied && name == "x" {
                            ui.insert("");
                        }
                    }
                    return;
                }
                "v" => {
                    self.clipboard = self
                        .clipboard
                        .take()
                        .or_else(|| arboard::Clipboard::new().ok());
                    if let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text().ok()) {
                        ui.insert(&text);
                    }
                    return;
                }
                _ => {}
            }
        }
        let mut combo = String::new();
        for (on, part) in [(ctrl, "ctrl+"), (alt, "alt+"), (shift && ctrl, "shift+")] {
            if on {
                combo.push_str(part);
            }
        }
        combo.push_str(&name);
        // Plain letters belong to a focused text field.
        let plain = !ctrl && !alt && matches!(key, Key::Character(_));
        if !(plain && ui.typing()) && ui.shortcut(&combo) {
            return;
        }
        let select = shift;
        let press = match key {
            Key::Named(NamedKey::Tab) => Press::Tab { back: shift },
            Key::Named(NamedKey::ArrowUp) => Press::Up,
            Key::Named(NamedKey::ArrowDown) => Press::Down,
            Key::Named(NamedKey::ArrowLeft) => Press::Left { select },
            Key::Named(NamedKey::ArrowRight) => Press::Right { select },
            Key::Named(NamedKey::Home) => Press::Home { select },
            Key::Named(NamedKey::End) => Press::End { select },
            Key::Named(NamedKey::Enter) => Press::Enter,
            Key::Named(NamedKey::Space) => Press::Space,
            Key::Named(NamedKey::Backspace) => Press::Backspace,
            Key::Named(NamedKey::Delete) => Press::Delete,
            _ => {
                // AltGr reports as Ctrl+Alt but still types characters.
                if let Some(text) = text.filter(|_| ctrl == alt) {
                    ui.insert(text);
                }
                return;
            }
        };
        ui.press(press);
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let spec = self.desk.window;
        #[allow(unused_mut)]
        let mut look = Window::default_attributes()
            .with_title("Kestrel")
            .with_visible(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(LogicalSize::new(spec.size[0], spec.size[1]))
            .with_min_inner_size(LogicalSize::new(spec.least[0], spec.least[1]));
        #[cfg(windows)]
        {
            use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
            look = look
                .with_no_redirection_bitmap(true)
                .with_undecorated_shadow(true)
                .with_corner_preference(CornerPreference::Round);
        }
        let opened = events
            .create_window(look)
            .map_err(|e| e.to_string())
            .and_then(|w| {
                let window = Arc::new(w);
                let gpu = Graphics::open(events, &window)?;
                Ok((window, gpu))
            });
        match opened {
            Ok((window, gpu)) => {
                self.gpu = Some(gpu);
                self.window = Some(window);
                self.dress();
                // Draw once before showing, so there is no blank flash.
                if let Err(e) = self.redraw() {
                    self.error = Some(e);
                    return events.exit();
                }
                if let Some(window) = &self.window {
                    window.set_visible(true);
                    window.request_redraw();
                }
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, event: Event) {
        match event {
            Event::Picked(program) => self.desk.add_build(&program),
            Event::ThemeEdited => {
                self.desk.reload();
                if let Some(gpu) = &mut self.gpu {
                    gpu.renderer.reset();
                }
                self.dress();
            }
            Event::Progress(percent) => self.desk.progress(percent),
            Event::Got(game) => {
                if self.desk.got(game)
                    && let Some(window) = self.window.clone()
                {
                    self.started(events, &window);
                }
            }
            Event::Finished(code) => {
                self.desk.finished(code);
                if let Some(window) = &self.window {
                    window.set_visible(true);
                    window.focus_window();
                }
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => return events.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.error = Some(e);
                    events.exit();
                }
                return;
            }
            WindowEvent::ModifiersChanged(keys) => {
                self.keys = keys.state();
                return;
            }
            // Build ages and theme folders may have changed meanwhile.
            WindowEvent::Focused(true) => self.desk.refresh(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(f64::from(self.scale()));
                let at = [p.x, p.y];
                self.pointer = Some(at);
                self.edge = self.edge_at(at);
                self.desk
                    .ui
                    .pointer_moved(self.edge.is_none().then_some(at));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.edge = None;
                self.desk.ui.pointer_moved(None);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Released {
                    self.desk.ui.pointer_up();
                } else if let (Some(edge), Some(window)) = (self.edge, &self.window) {
                    let _ = window.drag_resize_window(edge);
                } else if self.desk.ui.pointer_down() == Grab::Window
                    && let Some(window) = &self.window
                {
                    let twice = self
                        .pressed
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                    self.pressed = (!twice).then(Instant::now);
                    if twice {
                        window.set_maximized(!window.is_maximized());
                    } else {
                        let _ = window.drag_window();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * 48., y * 48.),
                    MouseScrollDelta::PixelDelta(p) => {
                        let p = p.to_logical::<f32>(f64::from(self.scale()));
                        (p.x, p.y)
                    }
                };
                // One swipe should move one profile, not several.
                let swipe = x.abs() > y.abs();
                let recent = self
                    .swiped
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(350));
                if swipe {
                    self.swiped = Some(Instant::now());
                }
                if !(swipe && (recent || x.abs() < 2.)) {
                    self.desk.ui.wheel(-x, -y);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    self.key(&event.logical_key, event.text.as_deref());
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.desk.ui.insert(&text),
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false)
            | WindowEvent::Focused(_) => {}
            _ => return,
        }
        self.work(events);
    }
}
