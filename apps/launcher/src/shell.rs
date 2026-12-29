//! The native window: input, presentation and processes.
use crate::sounds::Sounds;
use crate::{
    aloud, control,
    desk::{Ask, Desk, Stop},
    desktop,
    files::{self, Work},
    launch,
    library::{After, Result},
    sources, themes,
};
use kestrel_account::{Account, Online};
use kestrel_editor::{Hand, Mods, Stage};
use kestrel_interface::{
    gpu::Renderer,
    ui::{Grab, Pointer, Press},
};
use kestrel_store::machine::Machine;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::{CursorIcon, ResizeDirection, Window, WindowId},
};
#[cfg(windows)]
use winit::{dpi::PhysicalSize, window::Icon};

enum Event {
    /// A screen reader wants something.
    Reader(accesskit_winit::Event),
    Picked(PathBuf),
    PickedPlugin(PathBuf),
    PickedOwn(PathBuf),
    Try,
    PickedFolder(PathBuf),
    PickedShared(PathBuf),
    PickedPicture(PathBuf),
    Worked(files::Done),
    Copying(kestrel_store::import::Step),
    Fetched(sources::Done),
    /// The game wrote something.
    Wrote(Vec<control::Line>),
    Finished(Option<i32>),
    /// How far, and whether something came from Mojang and from Azul and GitHub.
    Progress(u8, [bool; 2]),
    /// The skin of an account arrived.
    Face,
    Got(launch::Checked, Result<launch::Ready>),
    Signed(Stop, kestrel_account::Result<Account>),
    ThemeEdited,
    News(Result<Vec<kestrel_stock::Story>>),
}

struct Graphics {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    stage: Option<Stage>,
    clear: bool,
    /// What the graphics card is called, and whether it is one of its own.
    card: (String, bool),
}

/// The number that Minecraft 1.8.9 has for a key. Unknown keys count as Escape.
fn game_key(key: KeyCode) -> i32 {
    use KeyCode::*;
    // Rows of keys whose numbers follow one another.
    const ROWS: [(i32, &[KeyCode]); 5] = [
        (
            2,
            &[
                Digit1,
                Digit2,
                Digit3,
                Digit4,
                Digit5,
                Digit6,
                Digit7,
                Digit8,
                Digit9,
                Digit0,
                Minus,
                Equal,
                Backspace,
                Tab,
                KeyQ,
                KeyW,
                KeyE,
                KeyR,
                KeyT,
                KeyY,
                KeyU,
                KeyI,
                KeyO,
                KeyP,
                BracketLeft,
                BracketRight,
                Enter,
                ControlLeft,
                KeyA,
                KeyS,
                KeyD,
                KeyF,
                KeyG,
                KeyH,
                KeyJ,
                KeyK,
                KeyL,
                Semicolon,
                Quote,
                Backquote,
                ShiftLeft,
                Backslash,
                KeyZ,
                KeyX,
                KeyC,
                KeyV,
                KeyB,
                KeyN,
                KeyM,
                Comma,
                Period,
                Slash,
                ShiftRight,
                NumpadMultiply,
                AltLeft,
                Space,
                CapsLock,
                F1,
                F2,
                F3,
                F4,
                F5,
                F6,
                F7,
                F8,
                F9,
                F10,
                NumLock,
                ScrollLock,
                Numpad7,
                Numpad8,
                Numpad9,
                NumpadSubtract,
                Numpad4,
                Numpad5,
                Numpad6,
                NumpadAdd,
                Numpad1,
                Numpad2,
                Numpad3,
                Numpad0,
                NumpadDecimal,
            ],
        ),
        (87, &[F11, F12]),
        (156, &[NumpadEnter, ControlRight]),
        (199, &[Home, ArrowUp, PageUp]),
        (207, &[End, ArrowDown, PageDown, Insert, Delete]),
    ];
    for (first, row) in ROWS {
        if let Some(at) = row.iter().position(|k| *k == key) {
            return first + at as i32;
        }
    }
    match key {
        NumpadDivide => 181,
        AltRight => 184,
        ArrowLeft => 203,
        ArrowRight => 205,
        _ => 1,
    }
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
        let info = adapter.get_info();
        let card = (
            info.name.trim().to_string(),
            info.device_type == wgpu::DeviceType::DiscreteGpu,
        );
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
            stage: None,
            clear,
            card,
        })
    }
}

struct App {
    desk: Desk,
    sounds: Sounds,
    events: EventLoopProxy<Event>,
    watched: Arc<Mutex<Option<PathBuf>>>,
    window: Option<Arc<Window>>,
    gpu: Option<Graphics>,
    start: Instant,
    pointer: Option<[f32; 2]>,
    edge: Option<ResizeDirection>,
    pressed: Option<Instant>,
    /// How large the window was when it last filled the screen.
    filled: Option<winit::dpi::PhysicalSize<u32>>,
    swiped: Option<Instant>,
    keys: ModifiersState,
    clipboard: Option<arboard::Clipboard>,
    /// What screen readers know about the window.
    reader: Option<accesskit_winit::Adapter>,
    failures: u32,
    error: Option<String>,
    over: bool,
    asked: Option<Instant>,
    /// When the flight was drawn last.
    flown: Option<Instant>,
    /// When something on screen moves on by itself.
    next: Option<Instant>,
}

impl From<accesskit_winit::Event> for Event {
    fn from(asked: accesskit_winit::Event) -> Self {
        Self::Reader(asked)
    }
}

/// Returns whether another version of Kestrel takes over.
pub fn run(desk: Desk) -> Result<bool> {
    let events = EventLoop::<Event>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    events.set_control_flow(ControlFlow::Wait);
    let watched = Arc::new(Mutex::new(None));
    watch(watched.clone(), events.create_proxy());
    let mut app = App {
        desk,
        sounds: Sounds::new(),
        events: events.create_proxy(),
        watched,
        window: None,
        gpu: None,
        start: Instant::now(),
        pointer: None,
        edge: None,
        pressed: None,
        filled: None,
        swiped: None,
        keys: ModifiersState::empty(),
        clipboard: None,
        reader: None,
        failures: 0,
        error: None,
        over: false,
        asked: None,
        flown: None,
        next: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(app.over), Err)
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

impl App {
    /// Ask Mojang for news now and then. Only themes that show it cause this.
    fn read_news(&mut self) {
        let recent = |t: Instant| t.elapsed() < Duration::from_secs(1800);
        if self.asked.is_some_and(recent) || !self.desk.shows_news() {
            return;
        }
        self.asked = Some(Instant::now());
        self.desk.news_state = "loading";
        self.desk.talk("Mojang", "For news about Minecraft");
        self.desk.refresh();
        let (events, file) = (
            self.events.clone(),
            self.desk.library.root.join("news.json"),
        );
        thread::spawn(move || {
            let _ = events.send_event(Event::News(kestrel_stock::news(&file)));
        });
    }
    /// How long one picture of the flight stays.
    fn pace(&self) -> Duration {
        Duration::from_millis(match () {
            () if self.desk.starts() => 10,
            () if self.desk.library.saved.calm => 60_000,
            () if self.desk.running.is_some() => 1000,
            () => 50,
        })
    }
    /// Look at the files that pages show again.
    fn list_again(&mut self) {
        for ask in self.desk.list_again() {
            if let Ask::Do(work) = ask {
                self.begin(work);
            }
        }
    }
    /// Do something that takes a while, and tell the desk when it is ready.
    fn begin(&self, work: Work) {
        let events = self.events.clone();
        thread::spawn(move || {
            let hear = events.clone();
            let done = work.run(&mut |step| {
                let _ = hear.send_event(Event::Copying(step.clone()));
            });
            let _ = events.send_event(Event::Worked(done));
        });
    }
    /// Let the player pick something, and send it on.
    fn pick(
        &self,
        picked: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static,
        event: impl FnOnce(PathBuf) -> Event + Send + 'static,
    ) {
        let events = self.events.clone();
        thread::spawn(move || {
            if let Some(file) = pollster::block_on(picked) {
                let _ = events.send_event(event(file.path().into()));
            }
        });
    }
    /// What this computer can do, for the first setup.
    fn measure(&mut self) {
        let (Some(window), Some(gpu)) = (&self.window, &self.gpu) else {
            return;
        };
        let Some(screen) = window.current_monitor() else {
            return;
        };
        let size = screen.size();
        let hz = screen.refresh_rate_millihertz().unwrap_or(60_000);
        self.desk.bring.machine = Some(Machine {
            gpu: gpu.card.0.clone(),
            strong: gpu.card.1,
            size: [size.width, size.height],
            hz: (hz + 500) / 1000,
            memory: 0.,
            threads: thread::available_parallelism().map_or(4, usize::from),
        });
    }
    /// Take a new picture of what the window covers, if the theme shows it.
    fn look_behind(&mut self) {
        let Some(window) = &self.window else { return };
        if self.desk.window.behind
            && let Some(shot) = desktop::look(window)
        {
            self.desk.set_desktop(shot.at, shot.picture);
            self.follow_desktop();
        }
    }
    fn follow_desktop(&mut self) {
        let Some(window) = &self.window else { return };
        if let Ok(at) = window.inner_position() {
            self.desk.place_desktop([at.x, at.y], self.scale());
        }
    }
    /// Whether the window fills the screen. On a Mac, winit finds out by giving the window a
    /// title bar for a moment, which loses clicks when every frame asks.
    fn maximized(&self) -> bool {
        self.window.as_ref().is_some_and(|w| {
            if cfg!(target_os = "macos") {
                self.filled == Some(w.inner_size())
            } else {
                w.is_maximized()
            }
        })
    }
    fn maximize(&mut self) {
        if let Some(window) = &self.window {
            let on = !window.is_maximized();
            window.set_maximized(on);
            self.filled = on.then(|| window.inner_size());
        }
    }
    /// How many pixels there are to one of the interface's.
    fn scale(&self) -> f32 {
        self.window.as_ref().map_or(1., |w| {
            let size = w.inner_size();
            let dpi = w.scale_factor() as f32;
            dpi * self.desk.larger([size.width, size.height], dpi)
        })
    }

    fn redraw(&mut self) -> Result<()> {
        self.desk.fade(Instant::now());
        let dpi = self.scale();
        let pace = self.pace();
        let maximized = self.maximized();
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
        let changed = self.desk.flew_past([size.width, size.height]);
        // Early by less than a frame, so that it keeps its pace.
        let due = self
            .flown
            .is_none_or(|t| t.elapsed() + Duration::from_millis(5) >= pace);
        if self.desk.shows_flight() && (changed || due && (self.desk.starts() || self.desk.flies()))
        {
            self.desk.fly([size.width, size.height], dpi);
            self.flown = Some(Instant::now());
        }
        if maximized != self.desk.maximized {
            self.desk.maximized = maximized;
            self.desk.refresh();
        }
        let logical = [size.width as f32 / dpi, size.height as f32 / dpi];
        let now = self.start.elapsed().as_secs_f64();
        match &mut self.desk.editor {
            Some(editor) => editor.update(&mut self.desk.ui, now, logical, logical, 1.),
            None => {
                self.desk.ui.update(now, logical);
                // Nothing clicks below a game or another window.
                if let Some(sound) = self.desk.hear().filter(|_| window.has_focus()) {
                    self.sounds.play(sound);
                }
            }
        }
        use wgpu::CurrentSurfaceTexture as Frame;
        match gpu.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let size = [size.width, size.height];
                if let Some(editor) = &mut self.desk.editor {
                    let new = || Stage::new(&gpu.device, &gpu.queue, gpu.config.format);
                    let stage = gpu.stage.get_or_insert_with(new);
                    let page = &mut gpu.renderer;
                    stage.draw(editor, page, &mut self.desk.ui, dpi, size, None, &view);
                } else {
                    gpu.stage = None;
                    gpu.renderer.draw(&mut self.desk.ui, dpi, size, &view);
                }
                window.pre_present_notify();
                gpu.queue.present(frame);
                self.failures = 0;
                if self.desk.ui.moving() || self.desk.editor.as_ref().is_some_and(|e| e.moving()) {
                    window.request_redraw();
                }
                let flies = self.desk.flies().then(|| Instant::now() + pace);
                self.next = flies.into_iter().chain(self.desk.fades()).min();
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
            let ui = &self.desk.ui;
            let editor = self.desk.editor.as_ref();
            window.set_ime_allowed(editor.map_or(ui.typing(), |e| e.typing(ui)));
        }
        if let Some(reader) = &mut self.reader {
            reader.update_if_active(|| aloud::page(&self.desk.ui, dpi));
        }
        self.point();
        Ok(())
    }

    fn point(&self) {
        let Some(window) = &self.window else { return };
        if let (None, Some(editor)) = (self.edge, &self.desk.editor) {
            return window.set_cursor(match editor.cursor(&self.desk.ui) {
                Hand::Plain => CursorIcon::Default,
                Hand::Press => CursorIcon::Pointer,
                Hand::Text => CursorIcon::Text,
                Hand::Cross => CursorIcon::Crosshair,
                Hand::Move => CursorIcon::Move,
                Hand::Across => CursorIcon::EwResize,
                Hand::Down => CursorIcon::NsResize,
                Hand::Falling => CursorIcon::NwseResize,
                Hand::Rising => CursorIcon::NeswResize,
            });
        }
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
        if self.maximized() {
            return None;
        }
        let size = window.inner_size().to_logical::<f32>(self.scale().into());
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
        window.set_theme(Some(if self.desk.library.look.light {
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

    /// Another theme is on screen.
    fn new_theme(&mut self) {
        if let Some(gpu) = &mut self.gpu {
            gpu.renderer.reset();
        }
        self.desk.ui.pointer_moved(self.pointer);
        self.dress();
    }
    fn work(&mut self, events: &ActiveEventLoop) {
        let light = self.desk.library.look.light;
        let asks = self.desk.work();
        self.carry_out(events, asks);
        if light != self.desk.library.look.light {
            self.dress();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
    fn carry_out(&mut self, events: &ActiveEventLoop, asks: Vec<Ask>) {
        for ask in asks {
            let Some(window) = self.window.clone() else {
                return;
            };
            match ask {
                Ask::Minimize => window.set_minimized(true),
                Ask::Maximize => self.maximize(),
                Ask::Close => events.exit(),
                Ask::HandOver => {
                    self.over = true;
                    events.exit();
                }
                Ask::NewTheme => {
                    self.new_theme();
                    self.look_behind();
                    self.read_news();
                }
                Ask::Open(path) => {
                    if let Err(e) = kestrel_store::open_path(&path) {
                        self.desk.notice = format!("Could not open {}. {e}", path.display());
                        self.desk.refresh();
                    }
                }
                Ask::Link(link) => {
                    if let Err(e) = kestrel_account::open_link(&link) {
                        self.desk.notice = format!("Could not open {link}. {e}");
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
                    self.pick(dialog.pick_file(), Event::Picked);
                }
                Ask::PickFolder => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose a folder to import from");
                    self.pick(dialog.pick_folder(), Event::PickedFolder);
                }
                Ask::PickShared => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose a profile or theme")
                        .add_filter("Kestrel profiles and themes", &["kprofile", "ktheme"]);
                    self.pick(dialog.pick_file(), Event::PickedShared);
                }
                Ask::PickPicture => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose a picture")
                        .add_filter("Pictures", &["png", "jpg", "jpeg"]);
                    self.pick(dialog.pick_file(), Event::PickedPicture);
                }
                Ask::Save(name, bytes) => {
                    let end = name.rsplit('.').next().unwrap_or_default().to_string();
                    let kind = match &*end {
                        "ktheme" => "Kestrel theme",
                        "txt" => "Text",
                        _ => "Kestrel profile",
                    };
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Save a file to share")
                        .add_filter(kind, &[end])
                        .set_file_name(name);
                    let events = self.events.clone();
                    let picked = dialog.save_file();
                    thread::spawn(move || {
                        if let Some(file) = pollster::block_on(picked) {
                            let path = file.path().into();
                            let done = Work::Write { path, bytes }.run(&mut |_| {});
                            let _ = events.send_event(Event::Worked(done));
                        }
                    });
                }
                Ask::Do(work) => self.begin(work),
                Ask::Show(path) => {
                    if let Err(e) = kestrel_store::show_path(&path) {
                        self.desk.notice = format!("Could not show {}. {e}", path.display());
                        self.desk.refresh();
                    }
                }
                Ask::PickPlugin => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose a plugin")
                        .add_filter("Kestrel plugins", &["wasm"]);
                    self.pick(dialog.pick_file(), Event::PickedPlugin);
                }
                Ask::PickOwn => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(&window)
                        .set_title("Choose the plugin you are building")
                        .add_filter("Kestrel plugins", &["wasm"]);
                    self.pick(dialog.pick_file(), Event::PickedOwn);
                }
                Ask::Try(stop) => {
                    let events = self.events.clone();
                    thread::spawn(move || {
                        while !stop.0.load(Ordering::Relaxed) {
                            if events.send_event(Event::Try).is_err() {
                                return;
                            }
                            thread::sleep(Duration::from_millis(100));
                        }
                    });
                }
                Ask::Fetch(job) => {
                    let events = self.events.clone();
                    thread::spawn(move || {
                        let _ = events.send_event(Event::Fetched(job.run()));
                    });
                }
                Ask::Copy(text) => {
                    if let Some(c) = self.clipboard() {
                        let _ = c.set_text(text);
                    }
                }
                Ask::Paste => {
                    if let Some(text) = self.clipboard().and_then(|c| c.get_text().ok())
                        && let Some(editor) = &mut self.desk.editor
                    {
                        editor.insert(&mut self.desk.ui, &text);
                    }
                }
                Ask::Started => self.started(events, &window),
                Ask::Get(folder, account, tools) => self.get(folder, account, tools),
                Ask::SignIn(stop) => {
                    let scene = self.desk.scene();
                    let events = self.events.clone();
                    let root = self.desk.library.root.clone();
                    thread::spawn(move || {
                        let done =
                            Account::sign_in(&Online, scene, kestrel_account::open_link, &stop.0);
                        let who = done.as_ref().ok().cloned();
                        let _ = events.send_event(Event::Signed(stop, done));
                        if let Some(who) = who {
                            who.keep_face(&root);
                            let _ = events.send_event(Event::Face);
                        }
                    });
                }
            }
        }
    }

    fn moved(&mut self, at: Option<[f32; 2]>) {
        match &mut self.desk.editor {
            Some(editor) => editor.pointer_moved(&mut self.desk.ui, at),
            None => self.desk.ui.pointer_moved(at),
        }
    }
    fn down(&mut self) -> Grab {
        let mods = self.mods();
        match &mut self.desk.editor {
            Some(editor) => editor.pointer_down(&mut self.desk.ui, mods),
            None => self.desk.ui.pointer_down(),
        }
    }
    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }
    fn mods(&self) -> Mods {
        Mods {
            ctrl: if cfg!(target_os = "macos") {
                self.keys.super_key()
            } else {
                self.keys.control_key()
            },
            shift: self.keys.shift_key(),
            alt: self.keys.alt_key(),
        }
    }
    /// Start or stop editing the theme on screen.
    fn toggle_editor(&mut self) {
        if self.desk.editor.is_some() {
            self.desk.close_editor();
        } else {
            if let Err(e) = self.desk.edit() {
                self.desk.notice = e;
                self.desk.refresh();
            }
            if let Some(gpu) = &mut self.gpu {
                gpu.renderer.reset();
            }
            self.dress();
        }
    }

    fn get(&self, folder: PathBuf, account: Option<Account>, tools: Option<PathBuf>) {
        let events = self.events.clone();
        let root = self.desk.library.root.clone();
        thread::spawn(move || {
            let checked = launch::check(account.as_ref());
            let shown = Mutex::new((0, [false; 2], events.clone()));
            let tell = |p: kestrel_stock::Progress| {
                let percent = (p.done * 100 / p.total.max(1)).min(100) as u8;
                if let Ok(mut shown) = shown.lock() {
                    let from = [p.online | shown.1[0], p.apple | shown.1[1]];
                    if percent <= shown.0 && from == shown.1 {
                        return;
                    }
                    (shown.0, shown.1) = (percent.max(shown.0), from);
                    let _ = shown.2.send_event(Event::Progress(shown.0, shown.1));
                }
            };
            let game = match tools {
                Some(tools) => {
                    kestrel_stock::install_newer(&folder, &tools, &tell).map(launch::Ready::Newer)
                }
                None => kestrel_stock::install(&folder, &tell).map(launch::Ready::Old),
            };
            let who = match &checked {
                launch::Checked::Renewed(who) => Some(who.clone()),
                _ => None,
            };
            let _ = events.send_event(Event::Got(checked, game));
            if let Some(who) = who {
                who.keep_face(&root);
                let _ = events.send_event(Event::Face);
            }
        });
    }

    /// The game is open, so this window makes room for it.
    fn make_room(&self, events: &ActiveEventLoop, window: &Window) {
        match self.desk.library.saved.after {
            // The game keeps running by itself.
            After::Close => events.exit(),
            After::Hide => window.set_visible(false),
            After::Stay => {}
        }
    }
    fn started(&mut self, events: &ActiveEventLoop, window: &Window) {
        // Launch control stays until the game is open. Other builds don't tell when that is.
        let official = self.desk.running.as_ref().is_some_and(|r| r.official);
        if !official || !self.desk.shows_launch() {
            self.make_room(events, window);
        }
        let child = self.desk.running.as_mut().and_then(|r| r.child.take());
        let Some(child) = child else { return };
        let Some(control) = &self.desk.control else {
            return;
        };
        let (log, stop) = (control.log.clone(), control.stop.clone());
        let accounts = self.desk.library.accounts.iter();
        let reader = control::Reader::new(accounts.map(|a| a.session().into()).collect());
        let events = self.events.clone();
        thread::spawn(move || {
            let code = control::watch(child, &log, reader, &stop, |lines| {
                let _ = events.send_event(Event::Wrote(lines));
            });
            let _ = events.send_event(Event::Finished(code));
        });
    }

    fn key(&mut self, key: &Key, text: Option<&str>, repeat: bool) {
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
        let name = match key {
            Key::Character(c) => c.to_lowercase(),
            Key::Named(NamedKey::Escape) => "escape".into(),
            Key::Named(k) => format!("{k:?}").to_lowercase(),
            _ => String::new(),
        };
        if ctrl && !alt && !shift && name == "e" {
            if !repeat {
                self.toggle_editor();
            }
            return;
        }
        let mods = self.mods();
        let ui = &mut self.desk.ui;
        if let Some(editor) = &mut self.desk.editor {
            let letter = matches!(key, Key::Character(_) | Key::Named(NamedKey::Space));
            // AltGr reports as Ctrl+Alt but still types characters.
            if letter && ctrl == alt && editor.typing(ui) {
                if let Some(text) = text {
                    editor.insert(ui, text);
                }
            } else {
                editor.key(ui, &name, mods, repeat);
            }
            return;
        }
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

/// The window's size and its distance from the corner of a screen that may be
/// smaller than what the theme asks for. Half of the 96 is for the taskbar.
fn fit(size: [f64; 2], least: [f64; 2], screen: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let free = [screen[0] - 32., screen[1] - 96.];
    let size = [0, 1].map(|i| size[i].min(free[i]).max(least[i]));
    (size, [0, 1].map(|i| ((screen[i] - size[i]) / 2.).max(0.)))
}
#[test]
fn the_window_fits_on_small_screens() {
    let fit = |screen| fit([1260., 790.], [720., 480.], screen);
    assert_eq!(fit([1920., 1080.]), ([1260., 790.], [330., 145.]));
    assert_eq!(fit([1366., 768.]), ([1260., 672.], [53., 48.]));
    assert_eq!(fit([640., 400.]), ([720., 480.], [0., 0.]));
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let spec = self.desk.window;
        let mut look = Window::default_attributes()
            .with_title("Kestrel")
            .with_visible(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(LogicalSize::new(spec.size[0], spec.size[1]))
            .with_min_inner_size(LogicalSize::new(spec.least[0], spec.least[1]));
        if let Some(screen) = events.primary_monitor() {
            let (scale, corner) = (screen.scale_factor(), screen.position());
            let all = screen.size().to_logical::<f64>(scale);
            let (size, at) = fit(spec.size, spec.least, [all.width, all.height]);
            let at = winit::dpi::LogicalPosition::new(at[0], at[1]).to_physical::<i32>(scale);
            look = look
                .with_inner_size(LogicalSize::new(size[0], size[1]))
                .with_position(winit::dpi::PhysicalPosition::new(
                    corner.x + at.x,
                    corner.y + at.y,
                ));
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::{
                CornerPreference, IconExtWindows, WindowAttributesExtWindows,
            };
            // The program's own icon, from build.rs.
            let icon = |size| Icon::from_resource(1, Some(PhysicalSize::new(size, size))).ok();
            look = look
                .with_window_icon(icon(32))
                .with_taskbar_icon(icon(256))
                .with_no_redirection_bitmap(true)
                .with_undecorated_shadow(true)
                .with_corner_preference(CornerPreference::Round);
        }
        let opened = events
            .create_window(look)
            .map_err(|e| e.to_string())
            .and_then(|w| {
                let window = Arc::new(w);
                let tell = self.events.clone();
                // This has to be there before the window shows.
                self.reader = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                    events, &window, tell,
                ));
                let gpu = Graphics::open(events, &window)?;
                Ok((window, gpu))
            });
        match opened {
            Ok((window, gpu)) => {
                self.gpu = Some(gpu);
                self.window = Some(window);
                self.measure();
                self.dress();
                self.look_behind();
                self.read_news();
                self.list_again();
                self.desk.begin();
                // Draw once before showing, so there is no blank flash.
                if let Err(e) = self.redraw() {
                    self.error = Some(e);
                    return events.exit();
                }
                if let Some(window) = &self.window {
                    window.set_visible(true);
                    window.request_redraw();
                }
                let home = &self.desk.updates.home;
                if let Some(say) = crate::update::works(home) {
                    self.desk.say(say, None);
                    self.desk.refresh();
                }
                if self.desk.library.saved.updates
                    && let Ok(Ask::Do(work)) = self.desk.look_for_updates()
                {
                    self.begin(work);
                }
                if let Some(command) = self.desk.first.take() {
                    let asks = self.desk.does(&command);
                    self.carry_out(events, asks);
                }
            }
            Err(e) => {
                self.error = Some(e);
                events.exit();
            }
        }
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(window)) = (cause, &self.window) {
            self.next = None;
            window.request_redraw();
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(self.next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn user_event(&mut self, events: &ActiveEventLoop, event: Event) {
        match event {
            Event::Picked(program) => self.desk.add_build(&program),
            Event::PickedPlugin(file) => self.desk.add_plugin(&file),
            Event::PickedOwn(file) => {
                let asks = self.desk.make(&file);
                self.carry_out(events, asks);
            }
            Event::Try => self.desk.try_out(),
            Event::PickedFolder(folder) => {
                let work = self.desk.picked_folder(&folder);
                self.begin(work);
            }
            Event::PickedPicture(file) => self.desk.bring_picture(&file),
            Event::PickedShared(file) => self.begin(Work::Read(file)),
            Event::Copying(step) => self.desk.copying(step),
            Event::Worked(done) => {
                let asks = self.desk.worked(done);
                self.carry_out(events, asks);
            }
            Event::Fetched(done) => self.desk.fetched(done),
            Event::ThemeEdited => {
                self.desk.reload();
                if let Some(gpu) = &mut self.gpu {
                    gpu.renderer.reset();
                }
                self.dress();
            }
            Event::News(news) => {
                match news {
                    Ok(list) => (self.desk.news, self.desk.news_state) = (list, ""),
                    Err(_) => self.desk.news_state = "offline",
                }
                self.desk.refresh();
            }
            Event::Progress(percent, online) => self.desk.progress(percent, online),
            Event::Face => {
                self.desk.find_faces();
                self.desk.refresh();
            }
            Event::Signed(stop, done) => {
                if self.desk.signed(&stop, done)
                    && let Some(window) = &self.window
                {
                    // The browser is in front of it.
                    window.focus_window();
                }
            }
            Event::Got(checked, game) => {
                if self.desk.got(checked, game)
                    && let Some(window) = self.window.clone()
                {
                    self.started(events, &window);
                }
            }
            Event::Wrote(lines) => {
                let open = self.desk.wrote(lines);
                let Some(window) = self.window.clone() else {
                    return;
                };
                if open && self.desk.shows_launch() {
                    self.make_room(events, &window);
                }
                if window.is_visible() == Some(false) {
                    return;
                }
            }
            Event::Reader(asked) => {
                use accesskit_winit::WindowEvent as Asked;
                if let Asked::ActionRequested(asked) = asked.window_event {
                    aloud::act(&mut self.desk.ui, asked);
                    self.work(events);
                }
            }
            Event::Finished(code) => {
                if self.desk.finished(code) {
                    self.new_theme();
                }
                self.list_again();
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
        if let (Some(reader), Some(window)) = (&mut self.reader, &self.window) {
            reader.process_event(window, &event);
        }
        if self.desk.starts() {
            let key = matches!(&event, WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed());
            let button = matches!(&event, WindowEvent::MouseInput { .. });
            if key || button {
                return self.desk.hurry();
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.desk.close_editor();
                return events.exit();
            }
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
            WindowEvent::Focused(true) => {
                if self.desk.come_back() {
                    self.new_theme();
                }
                self.list_again();
                self.look_behind();
                self.read_news();
            }
            WindowEvent::HoveredFile(_) => {
                self.desk.dropping = self.desk.editor.is_none();
                self.desk.refresh();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::HoveredFileCancelled => {
                self.desk.dropping = false;
                self.desk.refresh();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.desk.dropping = false;
                self.desk.refresh();
                if self.desk.editor.is_some() {
                    self.desk.bring_picture(&path);
                } else {
                    if let Some(work) = self.desk.dropped(&path) {
                        self.begin(work);
                    }
                }
            }
            WindowEvent::Moved(_) => self.follow_desktop(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(f64::from(self.scale()));
                let at = [p.x, p.y];
                self.pointer = Some(at);
                self.edge = self.edge_at(at);
                self.moved(self.edge.is_none().then_some(at));
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = None;
                self.edge = None;
                self.moved(None);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } if self.desk.listening() => {
                let button = match button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    MouseButton::Other(n) => i32::from(n).min(15),
                };
                self.desk.heard(button - 100);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Released {
                    match &mut self.desk.editor {
                        Some(editor) => editor.pointer_up(&mut self.desk.ui),
                        None => self.desk.ui.pointer_up(),
                    }
                } else if let (Some(edge), Some(window)) = (self.edge, &self.window) {
                    let _ = window.drag_resize_window(edge);
                } else if self.down() == Grab::Window
                    && let Some(window) = &self.window
                {
                    let twice = self
                        .pressed
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                    self.pressed = (!twice).then(Instant::now);
                    if twice {
                        self.maximize();
                    } else {
                        let window = window.clone();
                        self.look_behind();
                        let _ = window.drag_window();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Middle,
                ..
            } => {
                if let Some(editor) = &mut self.desk.editor {
                    editor.grab_canvas(state == ElementState::Pressed);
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
                let mods = self.mods();
                if let Some(editor) = &mut self.desk.editor {
                    editor.wheel(&mut self.desk.ui, -x, -y, mods);
                    return self.work(events);
                }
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
                if event.state == ElementState::Pressed && self.desk.listening() {
                    if let (PhysicalKey::Code(key), false) = (event.physical_key, event.repeat) {
                        self.desk.heard(game_key(key));
                    }
                } else if event.state == ElementState::Pressed {
                    self.key(&event.logical_key, event.text.as_deref(), event.repeat);
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => match &mut self.desk.editor {
                Some(editor) => editor.insert(&mut self.desk.ui, &text),
                None => self.desk.ui.insert(&text),
            },
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false)
            | WindowEvent::Focused(_) => {}
            _ => return,
        }
        self.work(events);
    }
}

#[test]
fn keys_have_the_numbers_the_game_uses() {
    use kestrel_plugins::panel::key_name;
    let keys = [
        (KeyCode::KeyA, "A"),
        (KeyCode::KeyM, "M"),
        (KeyCode::Space, "Space"),
        (KeyCode::F10, "F10"),
        (KeyCode::Numpad0, "Numpad 0"),
        (KeyCode::NumpadDecimal, "Numpad ."),
        (KeyCode::F12, "F12"),
        (KeyCode::ArrowRight, "Right"),
        (KeyCode::Delete, "Delete"),
        (KeyCode::ShiftRight, "Right Shift"),
    ];
    for (key, name) in keys {
        assert_eq!(key_name(game_key(key)), name);
    }
}
