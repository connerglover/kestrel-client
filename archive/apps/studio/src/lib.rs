//! Native, isolated HUD development surface. No game session or networking.
#![forbid(unsafe_code)]
pub mod bitmap;
pub mod capture;
mod caret;
mod history;
pub mod host;
pub mod paint;
mod panels;
pub mod profile;
pub mod profile_shader;
pub mod resources;
pub mod sprite;
use history::{History, Snapshot};
mod signals;
pub mod window;

use crate::{
    paint::Canvas,
    panels::{Command, Panels, Ui},
    signals::Signals,
};
use kestrel_runtime::safety::Session;
use kestrel_store::{References, Store};
use kestrel_styles::{Editor, Style};
use std::{
    error::Error,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::KeyEvent,
    keyboard::{KeyCode as K, ModifiersState, PhysicalKey},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const DEFAULT: &str = include_str!("default.kss");
const IDS: [&str; 2] = ["fps", "keystrokes"];
const ORANGE: [u8; 4] = [255, 165, 103, 255];

struct Drag {
    origin: [f32; 2],
    delta: [f32; 2],
    at: [f32; 2],
}
pub struct Studio {
    broker: kestrel_policy::Broker,
    safety: Option<Session>,
    locked: bool,
    local_only: bool,
    images: paint::Images,
    hud_font: Option<std::sync::Arc<bitmap::BitmapFont>>,
    plugins: Option<PathBuf>,
    store: Store,
    editor: Editor,
    signals: Signals,
    panels: Panels,
    visible: [bool; 2],
    selected: usize,
    edit: bool,
    code: bool,
    focused: bool,
    ctrl: [bool; 2],
    all: bool,
    bounds: [[f32; 4]; 2],
    screen: [f32; 2],
    drag: Option<Drag>,
    down: bool,
    shift: [bool; 2],
    shift_alone: bool,
    hidden_panels: bool,
    caret: usize,
    history: History,
    prior: Option<Snapshot>,
    typing: Option<Snapshot>,
    resize: Option<([f32; 2], f32)>,
    uncover: bool,
    status: Option<(String, Instant)>,
}
impl Studio {
    pub fn recovery() -> Result<Self> {
        let mut store = Store::recovery()?;
        store.set_kss(store.selected().id, DEFAULT)?;
        let mut studio = Self::from_store(store, None, false)?;
        studio.lockdown();
        Ok(studio)
    }

    pub fn bind_installation(&mut self, session: Session) {
        if session.blocked() {
            self.lockdown();
        }
        self.safety = Some(session);
    }

    pub fn locked(&self) -> bool {
        self.locked
    }

    // Recheck at authority changes and offscreen waits. The interactive window
    // monitors the same state off the rendering thread.
    fn check_session(&mut self) -> Result<()> {
        if self.safety.as_ref().is_some_and(Session::blocked) {
            self.lockdown();
        }
        if self.locked {
            return Err("Lockdown is read-only. Use kestrel lockdown status for recovery.".into());
        }
        Ok(())
    }

    /// Retire this session permanently. Preserve the draft in memory only.
    pub fn lockdown(&mut self) {
        if self.locked {
            return;
        }
        self.locked = true;
        self.broker.lockdown();
        self.signals.lockdown();
        self.plugins = None;
        self.images = Default::default();
        self.hud_font = None;
        self.bounds = [[0.; 4]; 2];
        let focused = self.focused;
        self.focus(false);
        self.focus(focused);
        self.panels = Panels::default();
        self.edit = true;
        self.hidden_panels = false;
        self.code = false;
        self.status = None;
    }

    pub fn open(data: &Path, plugins: &Path) -> Result<Self> {
        Self::open_with_plugins(data, Some(plugins))
    }

    /// Open the trusted editor without any guest or external visual assets.
    pub fn open_safe_mode(data: &Path) -> Result<Self> {
        Self::open_with_plugins(data, None)
    }

    fn open_with_plugins(data: &Path, plugins: Option<&Path>) -> Result<Self> {
        let mut store = Store::open(data)?;
        if store.is_new() {
            let id = store.selected().id;
            store.rename(id, "Competitive")?;
            store.set_kss(id, DEFAULT)?;
            store.set_references(
                id,
                References {
                    plugins: IDS.map(str::to_owned).into(),
                    ..Default::default()
                },
            )?;
            let minimal = store.create("Minimal", &DEFAULT.replace("196px", "142px"))?;
            store.set_references(
                minimal,
                References {
                    plugins: vec!["fps".into()],
                    ..Default::default()
                },
            )?;
            store.select(id)?;
            if plugins.is_some() {
                store.save()?;
            }
        }
        Self::from_store(store, plugins, plugins.is_some())
    }

    /// Open a saved profile for a clean capture without creating a store.
    pub fn open_capture(data: &Path, plugins: Option<&Path>) -> Result<Self> {
        let studio = Self::from_store(Store::open_existing(data)?, plugins, true)?;
        studio.check_images()?;
        Ok(studio)
    }

    /// Preview reviewed theme elements using only local style and sample HUD data.
    pub fn preview_theme(data: &Path, theme: &Path, elements: &str) -> Result<Self> {
        let mut studio = Self::from_store(Store::open_existing(data)?, None, false)?;
        let theme = kestrel_runtime::theme::Theme::read(theme)?;
        let merged = theme.apply(studio.editor.source(), elements)?;
        studio.editor = Editor::new(&merged)?;
        studio.images = paint::load_images(
            &theme.overlay_images(&studio.store.selected().backgrounds, elements)?,
        )?;
        studio.check_images()?;
        Ok(studio)
    }

    fn from_store(store: Store, plugins: Option<&Path>, load_images: bool) -> Result<Self> {
        let editor = Editor::new(&store.selected().kss)?;
        let visible = IDS.map(|id| store.selected().references.plugins.iter().any(|p| p == id));
        let signals = plugins.map_or_else(Signals::disabled, |dir| Signals::load(dir, visible));
        Ok(Self {
            broker: kestrel_policy::Broker::new(store.selected().id),
            safety: None,
            locked: false,
            local_only: false,
            images: if load_images {
                paint::load_images(&store.selected().backgrounds)?
            } else {
                Default::default()
            },
            hud_font: None,
            plugins: plugins.map(PathBuf::from),
            store,
            editor,
            signals,
            panels: Panels::default(),
            visible,
            selected: usize::from(visible[1]),
            edit: true,
            code: false,
            focused: false,
            ctrl: [false; 2],
            all: false,
            bounds: [[0.; 4]; 2],
            screen: [1280., 800.],
            drag: None,
            down: false,
            shift: [false; 2],
            shift_alone: false,
            hidden_panels: false,
            caret: 0,
            history: History::default(),
            prior: None,
            typing: None,
            resize: None,
            uncover: false,
            status: None,
        })
    }
    /// Host-selected data only. KSS chooses a family, never a path.
    pub fn set_hud_font(&mut self, font: Option<bitmap::BitmapFont>) {
        if self.plugins.is_some() {
            self.hud_font = font.map(std::sync::Arc::new);
        }
    }
    pub fn presented(&mut self) {
        self.signals.presented()
    }
    pub fn exit_requested(&self) -> bool {
        false
    }
    pub fn focus(&mut self, on: bool) {
        self.focused = on;
        self.signals.focus(on && !self.edit);
        if !on {
            self.drag = None;
            self.down = false;
            self.ctrl = [false; 2];
            self.shift = [false; 2];
            self.shift_alone = false;
            self.resize = None;
            self.finish_gesture();
            self.finish_typing();
            self.panels.cancel()
        }
    }
    fn notice(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()))
    }
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            source: self.editor.source().into(),
            visible: self.visible,
            selected: self.selected,
        }
    }
    // A typed replacement can pass through several syntactically valid
    // prefixes. Only commit the final one to undo history.
    fn finish_typing(&mut self) {
        if self.editor.diagnostic().is_none()
            && let Some(old) = self.typing.take()
        {
            self.history.record(old, self.editor.source(), self.visible);
        }
    }
    fn cancel_typing(&mut self) {
        if let Some(old) = self.typing.take() {
            self.editor = Editor::new(&old.source).expect("last validated stylesheet");
        } else {
            self.editor.discard_draft();
        }
        self.locate();
    }
    fn finish_gesture(&mut self) {
        if let Some(old) = self.prior.take() {
            self.history.record(old, self.editor.source(), self.visible);
        }
    }
    fn step(&mut self, redo: bool) -> Result<()> {
        if self.editor.diagnostic().is_some() {
            return Ok(());
        }
        if let Some(state) = self.history.step(self.snapshot(), redo) {
            self.editor = Editor::new(&state.source)?;
            self.selected = state.selected;
            if state.visible != self.visible {
                self.visible = state.visible;
                self.restart()
            }
            self.all = false;
            self.caret = self.editor.source().len();
            self.uncover = true;
        }
        Ok(())
    }
    fn locate(&mut self) {
        self.all = false;
        self.caret = self
            .editor
            .draft()
            .find(&format!("#{}", IDS[self.selected]))
            .unwrap_or_default();
    }
    fn mode(&mut self, edit: bool) {
        if self.locked {
            return;
        }
        if self.editor.diagnostic().is_some() {
            self.notice("Fix KSS or press Esc to discard the draft");
            return;
        }
        self.finish_typing();
        self.edit = edit;
        self.hidden_panels = false;
        self.shift_alone = false;
        self.resize = None;
        self.finish_gesture();
        self.drag = None;
        self.panels.cancel();
        self.down = false;
        self.all = false;
        self.signals.focus(self.focused && !edit)
    }
    /// Approve only the inspected bytes for this profile session. No stored grant.
    pub fn activate_fps_package(
        &mut self,
        package: &kestrel_runtime::package::Package<'_>,
        approved: [u8; 32],
    ) -> Result<()> {
        self.check_session()?;
        if self.plugins.is_none() {
            return Err("FPS packages are disabled in safe mode".into());
        }
        if package.package_sha256() != approved {
            return Err("FPS package differs from the approved SHA-256".into());
        }
        if !self.visible[0] {
            return Err("Enable the FPS display before activating a package".into());
        }
        self.signals.activate(package)?;
        Ok(())
    }
    /// Only offscreen captures may wait for the first interpreter result.
    pub fn prepare_fps_capture(&mut self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.signals.session_active() && Instant::now() < deadline {
            self.check_session()?;
            self.signals.update();
            if self.signals.session_active() && self.signals.fps.is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Err("No FPS package response for capture".into())
    }
    fn restart(&mut self) {
        if self.check_session().is_err() {
            return;
        }
        if let Some(dir) = &self.plugins {
            self.signals.reload(dir, self.visible);
        }
        self.signals.focus(self.focused && !self.edit);
    }
    fn check_images(&self) -> Result<()> {
        for (i, id) in IDS.into_iter().enumerate() {
            if self.images[i].is_none()
                && [false, true]
                    .into_iter()
                    .any(|state| self.editor.style(id, state).background_image)
            {
                return Err(format!("Missing {id}.png for asset(self)").into());
            }
        }
        Ok(())
    }
    fn persist<T>(
        &mut self,
        next: u64,
        prepare: impl FnOnce(&kestrel_store::Profile) -> kestrel_store::Result<T>,
    ) -> Result<T> {
        self.check_session()?;
        if self.editor.diagnostic().is_some() {
            return Err("Fix the KSS draft before saving".into());
        }
        if self.plugins.is_some() {
            self.check_images()?;
        }
        let plugins = [(IDS[0], self.visible[0]), (IDS[1], self.visible[1])];
        Ok(self
            .store
            .save_presentation(self.editor.source(), &plugins, next, prepare)?)
    }
    fn save(&mut self) -> Result<()> {
        self.persist(self.store.selected().id, |_| Ok(()))
    }
    fn choose(&mut self, next: u64) -> Result<()> {
        if next == self.store.selected().id {
            return self.save();
        }
        // The destination may inherit the source's unsaved style. Validate that
        // effective style in the same transaction that publishes the switch.
        let load_images = self.plugins.is_some();
        (self.editor, self.images) = self.persist(next, |profile| {
            let editor = Editor::new(&profile.kss)
                .map_err(|_| kestrel_store::Error::Invalid("Invalid profile stylesheet."))?;
            let images = if load_images {
                paint::load_images(&profile.backgrounds)
                    .map_err(|_| kestrel_store::Error::Invalid("Invalid HUD image."))?
            } else {
                Default::default()
            };
            Ok((editor, images))
        })?;
        self.history = History::default();
        self.prior = None;
        self.visible = IDS.map(|id| {
            self.store
                .selected()
                .references
                .plugins
                .iter()
                .any(|p| p == id)
        });
        self.selected = usize::from(self.visible[1]);
        self.locate();
        self.uncover = true;
        // Never move a session grant into a different profile.
        self.broker.new_session(next);
        self.check_session()?;
        if let Some(dir) = &self.plugins {
            self.signals = Signals::load(dir, self.visible);
        }
        self.signals.focus(self.focused && !self.edit);
        Ok(())
    }
    fn command(&mut self, cmd: Command) -> Result<()> {
        if self.locked {
            return Err("Lockdown is read-only".into());
        }
        if cmd != Command::Consumed {
            self.finish_typing();
        }
        let id = IDS[self.selected];
        let old = if matches!(
            cmd,
            Command::Set(..) | Command::Toggle(_) | Command::Reset | Command::Select(_)
        ) && self.prior.is_none()
        {
            if self.down {
                self.prior = Some(self.snapshot());
                None
            } else {
                Some(self.snapshot())
            }
        } else {
            None
        };
        match cmd {
            Command::Consumed => {}
            Command::Save => {
                self.save()?;
                self.mode(false);
                self.notice("Saved on this device")
            }
            Command::Preview => self.mode(false),
            Command::Reset => {
                self.editor.edit(DEFAULT)?;
                self.visible = [true, self.store.selected().name != "Minimal"];
                self.selected = usize::from(self.visible[1]);
                self.locate();
                self.restart()
            }
            Command::Undo => self.step(false)?,
            Command::Redo => self.step(true)?,
            Command::Caret(n) => {
                self.caret = self
                    .editor
                    .draft()
                    .floor_char_boundary(n.min(self.editor.draft().len()));
                self.all = false
            }
            Command::Profile(id) => self.choose(id)?,
            Command::Code(code) => {
                if self.editor.diagnostic().is_none() {
                    self.code = code;
                    self.locate()
                }
            }
            Command::Select(s) => {
                self.selected = usize::from(s == "keystrokes");
                if !self.visible[self.selected] {
                    self.visible[self.selected] = true;
                    self.restart()
                }
                self.locate();
                self.uncover = true;
            }
            Command::Toggle(s) => {
                let i = usize::from(s == "keystrokes");
                self.visible[i] = !self.visible[i];
                if !self.visible[self.selected] && self.visible[1 - self.selected] {
                    self.selected = 1 - self.selected;
                    self.locate();
                }
                self.restart()
            }
            Command::Set(prop, value) => {
                if matches!(prop, "x" | "y") {
                    self.set_screen(prop, &value)?;
                } else {
                    self.editor.set_visual(id, false, prop, &value)?;
                }
                self.uncover = true
            }
        }
        if let Some(old) = old {
            self.history.record(old, self.editor.source(), self.visible)
        }
        Ok(())
    }
    fn set_screen(&mut self, prop: &str, value: &str) -> Result<()> {
        let i = self.selected;
        let a = usize::from(prop == "y");
        let style = self.editor.style(IDS[i], false);
        let base = [style.x, style.y][a];
        let offset = [style.offset_x, style.offset_y][a];
        let limit = (self.screen[a] - self.bounds[i][a + 2]).max(0.).floor();
        let next = value
            .trim_end_matches("px")
            .parse::<f32>()?
            .clamp(0., limit);
        let fitted = base.clamp(0., limit);
        if offset != 0. || fitted != base {
            self.editor.set(
                IDS[i],
                false,
                ["offset-x", "offset-y"][a],
                &format!("{}px", next - fitted),
            )?;
        } else {
            self.editor.set(IDS[i], false, prop, &format!("{next}px"))?;
        }
        Ok(())
    }
    fn panel(
        &mut self,
        c: Option<&mut Canvas>,
        p: [f32; 2],
        down: bool,
        activate: bool,
    ) -> Option<Command> {
        let selected = IDS[self.selected];
        let err = self.editor.diagnostic().map(ToString::to_string);
        let ui = Ui {
            selected,
            style: self.editor.style(selected, false),
            placed: self.bounds[self.selected],
            showing: self.visible,
            profile: &self.store.selected().name,
            profile_id: self.store.selected().id,
            profiles: self.store.profiles(),
            caret: self.caret,
            all: self.all,
            history: if self.typing.is_some() {
                [true, false]
            } else {
                self.history.status()
            },
            source: self.editor.draft(),
            error: err.as_deref(),
            code: self.code,
        };
        if let Some(c) = c {
            self.panels.draw(c, &ui);
            None
        } else {
            if activate {
                self.panels.activate(&ui)
            } else {
                self.panels.pointer(p, down, &ui)
            }
        }
    }
    pub fn pointer(&mut self, pos: [f32; 2], down: bool) {
        if self.locked {
            if down {
                self.notice("Read only. Run kestrel lockdown status to recover.");
            }
            return;
        }
        if !self.edit {
            if down
                && pos[0] >= 18.
                && pos[0] <= 200.
                && pos[1] >= self.screen[1] - 45.
                && pos[1] <= self.screen[1] - 17.
            {
                self.mode(true)
            }
            return;
        }
        if !down {
            self.finish_gesture();
        }
        if down {
            self.shift_alone = false;
        }
        let start = down && !self.down;
        if start {
            self.finish_typing();
        }
        self.down = down;
        if let Some(([sx, sy], base)) = self.resize {
            if !down {
                self.resize = None;
                self.panels.cancel();
                return;
            }
            let val = (base + ((pos[0] - sx) + (pos[1] - sy)) / 260.).clamp(0.6, 1.8);
            if let Err(e) = self.command(Command::Set("scale", format!("{val:.2}"))) {
                self.notice(e.to_string())
            }
            return;
        }
        if let Some(d) = self.drag.as_mut() {
            let [_, _, w, h] = self.bounds[self.selected];
            d.at = [
                (pos[0] - d.delta[0])
                    .round()
                    .clamp(0., (self.screen[0] - w).max(0.)),
                (pos[1] - d.delta[1])
                    .round()
                    .clamp(0., (self.screen[1] - h).max(0.)),
            ];
            if !down {
                let [x, y] = d.at;
                let [from_x, from_y, ..] = d.origin;
                if (x - from_x).abs() < 1. && (y - from_y).abs() < 1. {
                    self.drag = None;
                    self.panels.cancel();
                    return;
                }
                let old = self.snapshot();
                if let Err(e) = self.editor.set_many(
                    IDS[self.selected],
                    false,
                    &[
                        ("x", &format!("{x}px")),
                        ("y", &format!("{y}px")),
                        ("offset-x", "0px"),
                        ("offset-y", "0px"),
                    ],
                ) {
                    self.notice(e.to_string())
                }
                self.drag = None;
                self.history.record(old, self.editor.source(), self.visible);
                self.panels.cancel();
                self.uncover = true;
            }
            return;
        }
        if !self.hidden_panels
            && let Some(cmd) = self.panel(None, pos, down, false)
        {
            if let Err(e) = self.command(cmd) {
                self.notice(e.to_string())
            }
            return;
        }
        if !start || self.editor.diagnostic().is_some() {
            return;
        }
        let [x, y, w, h] = self.bounds[self.selected];
        let grip = resize_grip([x, y, w, h], self.screen);
        if self.visible[self.selected]
            && w > 0.
            && (pos[0] - grip[0] - 6.).abs() < 11.
            && (pos[1] - grip[1] - 6.).abs() < 11.
        {
            self.resize = Some((pos, self.editor.style(IDS[self.selected], false).scale));
            return;
        }
        for i in (0..2).rev() {
            let [x, y, w, h] = self.bounds[i];
            if self.visible[i] && pos[0] >= x && pos[0] < x + w && pos[1] >= y && pos[1] < y + h {
                self.selected = i;
                self.locate();
                self.drag = Some(Drag {
                    origin: [x, y],
                    delta: [pos[0] - x, pos[1] - y],
                    at: [x, y],
                });
                break;
            }
        }
    }
    fn modifiers_changed(&mut self, state: ModifiersState) {
        // Reconcile releases for platforms that report an aggregate state but
        // can omit a side-specific release when both modifier keys were held.
        if !state.control_key() {
            self.ctrl = [false; 2];
        }
        if !state.shift_key() {
            self.shift = [false; 2];
        }
    }
    pub fn key(&mut self, e: &KeyEvent) {
        let PhysicalKey::Code(k) = e.physical_key else {
            if e.state.is_pressed() {
                self.shift_alone = false;
            }
            return;
        };
        self.keyboard(k, e.state.is_pressed(), e.repeat, e.text.as_deref())
    }
    /// Inputs terminate in Studio. Only a focused preview can publish logical
    /// actions to the bounded guest worker. No OS or game events are emitted.
    pub fn keyboard(&mut self, k: K, pressed: bool, repeat: bool, typed: Option<&str>) {
        if !self.focused {
            return;
        }
        if k != K::ShiftRight && pressed {
            self.shift_alone = false;
        }
        let ctrl = self.ctrl.contains(&true);
        if ctrl && self.shift.contains(&true) && k == K::F12 && pressed && !repeat {
            self.lockdown();
            self.local_only = self
                .safety
                .as_ref()
                .is_none_or(|session| session.engage().is_err());
            if self.local_only {
                self.notice("Only this session stopped. Check the installation folder.");
                eprintln!("Could not persist lockdown. Other sessions may still be active.");
            }
            return;
        }
        match k {
            K::ControlLeft | K::ControlRight => {
                self.ctrl[usize::from(k == K::ControlRight)] = pressed;
                return;
            }
            K::ShiftLeft => {
                self.shift[0] = pressed;
                return;
            }
            K::ShiftRight => {
                let was_held = std::mem::replace(&mut self.shift[1], pressed);
                let can_switch = !self.edit || !self.code;
                if pressed {
                    if !repeat && !was_held {
                        self.shift_alone = can_switch && !self.down && !ctrl && !self.shift[0];
                    }
                } else if std::mem::take(&mut self.shift_alone) && can_switch {
                    self.mode(!self.edit);
                }
                return;
            }
            _ => {}
        }
        let shift = self.shift.contains(&true);
        if self.locked {
            return;
        }
        if self.edit && !self.code && !ctrl && pressed && k == K::KeyH {
            if !repeat && !self.down {
                self.hidden_panels = !self.hidden_panels;
                self.panels.cancel();
                if self.hidden_panels {
                    self.notice("H to show editor")
                }
            }
            return;
        }
        if k == K::Escape && pressed {
            if repeat {
                return;
            }
            if self.editor.diagnostic().is_some() {
                self.cancel_typing()
            } else if self.code && self.edit {
                self.finish_typing();
                self.code = false
            } else {
                self.mode(!self.edit)
            }
            return;
        }
        if !self.edit {
            let mask = match k {
                K::KeyW => 1,
                K::KeyA => 2,
                K::KeyS => 4,
                K::KeyD => 8,
                K::Space => 16,
                _ => 0,
            };
            if pressed {
                self.signals.input.actions |= mask
            } else {
                self.signals.input.actions &= !mask
            }
            self.signals.update();
            return;
        }
        if !pressed {
            return;
        }
        if ctrl {
            if repeat {
                return;
            }
            let cmd = match k {
                K::KeyZ if !self.down => {
                    if shift {
                        Command::Redo
                    } else {
                        Command::Undo
                    }
                }
                K::KeyY if !self.down => Command::Redo,
                K::KeyS => {
                    self.finish_typing();
                    match self.save() {
                        Ok(()) => self.notice("Saved on this device"),
                        Err(e) => self.notice(e.to_string()),
                    }
                    return;
                }
                K::KeyA if self.code => {
                    self.finish_typing();
                    self.all = true;
                    self.notice("All KSS selected");
                    return;
                }
                _ => return,
            };
            if let Err(e) = self.command(cmd) {
                self.notice(e.to_string())
            }
            return;
        }
        if !self.hidden_panels {
            if k == K::Tab {
                self.panels.tab(shift);
                return;
            }
            if k == K::Enter && self.panels.has_focus() {
                if repeat {
                    return;
                }
                if let Some(cmd) = self.panel(None, [0.; 2], false, true) {
                    if let Err(e) = self.command(cmd) {
                        self.notice(e.to_string())
                    }
                    return;
                }
            }
        }
        if self.code {
            let mut source = self.editor.draft().to_owned();
            let at = source.floor_char_boundary(self.caret.min(source.len()));
            if let Some(next) = caret::move_to(&source, at, k) {
                self.all = false;
                self.finish_typing();
                self.caret = next;
                return;
            }
            let text = match k {
                K::Backspace | K::Delete => "",
                K::Enter => "\n",
                _ => match typed {
                    Some(t) if !t.chars().any(char::is_control) => t,
                    _ => return,
                },
            };
            let range = if self.all {
                0..source.len()
            } else {
                match k {
                    K::Backspace => source.floor_char_boundary(at.saturating_sub(1))..at,
                    K::Delete => at..source.ceil_char_boundary((at + 1).min(source.len())),
                    _ => at..at,
                }
            };
            self.caret = range.start + text.len();
            self.all = false;
            source.replace_range(range, text);
            if self.typing.is_none() {
                self.typing = Some(self.snapshot());
            }
            let _ = self.editor.edit(&source);
            self.caret = self.caret.min(self.editor.draft().len());
            return;
        }
        if self.panels.has_focus() || self.down || !self.visible[self.selected] {
            return;
        }
        let step = if shift { 10. } else { 1. };
        let mut style = self.editor.style(IDS[self.selected], false);
        // Window systems may deliver several repeats before the next redraw.
        let [_, _, w, h] = self.bounds[self.selected];
        style.x = fit_axis(style.x, style.offset_x, self.screen[0] - w);
        style.y = fit_axis(style.y, style.offset_y, self.screen[1] - h);
        let (field, val) = match k {
            K::ArrowUp => ("y", style.y - step),
            K::ArrowDown => ("y", style.y + step),
            K::ArrowLeft => ("x", style.x - step),
            K::ArrowRight => ("x", style.x + step),
            _ => return,
        };
        if let Err(e) = self.command(Command::Set(field, format!("{}px", val.max(0.)))) {
            self.notice(e.to_string())
        }
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        c.backdrop();
        self.draw_elements(c, true, false);
    }

    /// Build the same HUD over a host-rendered scene. No background quad.
    pub fn draw_overlay(&mut self, c: &mut Canvas) {
        self.draw_elements(c, false, false);
    }

    /// Draw just the HUD on the canonical backdrop, with sample values when
    /// this capture does not use guests.
    pub fn draw_clean_capture(&mut self, c: &mut Canvas, font: Option<bitmap::BitmapFont>) {
        if !self.locked {
            self.hud_font = font.map(std::sync::Arc::new);
        }
        c.backdrop();
        self.draw_elements(c, false, true);
    }

    fn draw_elements(&mut self, c: &mut Canvas, standalone: bool, clean: bool) {
        c.images.clone_from(&self.images);
        c.hud_font.clone_from(&self.hud_font);
        self.screen = [c.width, c.height];
        let (available, fps, keys) = if clean && self.plugins.is_none() && !self.locked {
            ([true; 2], Some(60), 0)
        } else {
            self.signals.update();
            (
                self.signals.available(),
                self.signals.fps,
                self.signals.keys.unwrap_or(0),
            )
        };
        for (i, id) in IDS.iter().enumerate() {
            if !self.visible[i] || !available[i] {
                self.bounds[i] = [0.; 4];
                continue;
            }
            let mut s = self.editor.style(id, false);
            if i == self.selected
                && let Some(d) = &self.drag
            {
                [s.x, s.y] = d.at;
                s.offset_x = 0.;
                s.offset_y = 0.;
            }
            let px = s.font_size * s.scale;
            let pad = s.padding * s.scale;
            let unit = px * 2.5;
            let gap = px * 0.21;
            let (w, h) = if i == 0 {
                (px * 4.24 + pad * 2., px + pad * 2.)
            } else {
                (3. * unit + gap * 2., unit * 2.55 + gap * 2.)
            };
            let x = fit_axis(s.x, s.offset_x, c.width - w);
            let y = fit_axis(s.y, s.offset_y, c.height - h);
            self.bounds[i] = [x, y, w, h];
            if i == 0 {
                let value = fps.map_or_else(|| "– FPS".to_string(), |n| format!("{n} FPS"));
                tile(c, self.bounds[i], s, &value, px, i);
            } else {
                let step = unit + gap;
                for (j, (dx, dy, t)) in [
                    (1., 0., "W"),
                    (0., 1., "A"),
                    (1., 1., "S"),
                    (2., 1., "D"),
                    (0., 2., ""),
                ]
                .into_iter()
                .enumerate()
                {
                    let on = keys & (1 << j) != 0;
                    let k = self.editor.style(id, on);
                    let (bw, bh) = if j == 4 {
                        (w, unit * 0.55)
                    } else {
                        (unit, unit)
                    };
                    tile(c, [x + dx * step, y + dy * step, bw, bh], k, t, px, i);
                }
            }
            if !clean && self.edit && i == self.selected {
                for a in [x - 7., x + w + 6.] {
                    c.rect([a, y - 7., 1., h + 14.], 0., ORANGE);
                }
                let grip = resize_grip(self.bounds[i], self.screen);
                c.rect(
                    [grip[0] - 1., grip[1] - 1., 15., 15.],
                    3.,
                    [18, 23, 29, 255],
                );
                c.rect(grip, 2., ORANGE);
                for b in [y - 7., y + h + 6.] {
                    c.rect([x - 7., b, w + 14., 1.], 0., ORANGE)
                }
            }
        }
        if clean {
            return;
        }
        if self.edit && !self.hidden_panels && self.drag.is_none() && self.resize.is_none() {
            let resized = self.panels.prepare(self.screen);
            if (resized || self.uncover) && !self.down {
                self.panels.uncover(self.bounds[self.selected]);
                self.uncover = false;
            }
            self.panel(Some(c), [0.; 2], false, false);
        }
        if standalone {
            let msg = if self.local_only {
                "Lockdown · Session only"
            } else if self.locked {
                "Lockdown · Read only"
            } else if self.visible.iter().zip(available).any(|(v, a)| *v && !a) {
                "Plugin missing or suspended"
            } else if self.edit {
                "HUD lab · Offline"
            } else {
                "HUD lab · Right Shift to edit"
            };
            c.rect([18., c.height - 45., 182., 28.], 6., [10, 15, 20, 223]);
            c.text([27., c.height - 38.], msg, 12., [255; 4]);
        }
        if let Some((msg, t)) = &self.status
            && t.elapsed() < Duration::from_secs(3)
        {
            let w = (msg.chars().count() as f32 * 8. + 38.).min(c.width);
            c.rect([(c.width - w) / 2., 76., w, 30.], 8., [18, 20, 27, 254]);
            c.text([(c.width - w) / 2. + 10., 84.], msg, 13., [255; 4]);
        }
    }
}

fn fit_axis(v: f32, offset: f32, limit: f32) -> f32 {
    let max = limit.max(0.).floor();
    (v.clamp(0., max) + offset).clamp(0., max)
}
fn resize_grip([x, y, w, h]: [f32; 4], screen: [f32; 2]) -> [f32; 4] {
    [
        (x + w).min(screen[0] - 15.),
        (y + h).min(screen[1] - 15.),
        13.,
        13.,
    ]
}

fn tile(c: &mut Canvas, r: [f32; 4], s: Style, t: &str, size: f32, slot: usize) {
    let fade = |mut color: [u8; 4]| {
        color[3] = (f32::from(color[3]) * s.opacity).round() as u8;
        color
    };
    c.image_box(r, s, slot);
    let [x, y, w, h] = r;
    let color = fade(s.color);
    if t.is_empty() {
        c.rect([x + w * 0.38, y + h * 0.46, w * 0.24, 3.], 1.5, color)
    } else {
        let tw = c.hud_measure(t, size, s.font_family);
        let size = if tw > w && tw > 0. {
            size * w / tw
        } else {
            size
        };
        let width = tw.min(w);
        c.hud_text(
            [x + (w - width) / 2., y + (h - size) / 2.],
            t,
            size,
            color,
            s.font_family,
        );
    }
}

#[cfg(test)]
mod integration;
