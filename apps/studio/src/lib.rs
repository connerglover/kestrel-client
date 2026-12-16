//! Native, isolated HUD development surface. No game session or networking.
#![forbid(unsafe_code)]
pub mod capture;
pub mod paint;
mod panels;
mod signals;
pub mod window;

use crate::{
    paint::Canvas,
    panels::{Command, Panels, Ui},
    signals::Signals,
};
use kestrel_store::{References, Store};
use kestrel_styles::{Editor, Style};
use std::{
    error::Error,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::KeyEvent,
    keyboard::{KeyCode as K, PhysicalKey},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const DEFAULT: &str = include_str!("default.kss");
const IDS: [&str; 2] = ["fps", "keystrokes"];
const ORANGE: [u8; 4] = [255, 165, 103, 255];

struct Drag {
    delta: [f32; 2],
    at: [f32; 2],
}
pub struct Studio {
    dir: PathBuf,
    store: Store,
    editor: Editor,
    signals: Signals,
    panels: Panels,
    visible: [bool; 2],
    selected: usize,
    edit: bool,
    code: bool,
    focused: bool,
    ctrl: bool,
    all: bool,
    bounds: [[f32; 4]; 2],
    screen: [f32; 2],
    drag: Option<Drag>,
    down: bool,
    status: Option<(String, Instant)>,
}
impl Studio {
    pub fn open(data: &Path, plugins: &Path) -> Result<Self> {
        let mut store = Store::open(data)?;
        if !data.join("profiles.json").try_exists()? {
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
            let minimal = store.create(
                "Minimal",
                &DEFAULT.replace("386px", "30px").replace("196px", "30px"),
            )?;
            store.set_references(
                minimal,
                References {
                    plugins: vec!["fps".into()],
                    ..Default::default()
                },
            )?;
            store.select(id)?;
            store.save()?;
        }
        let editor = Editor::new(&store.selected().kss)?;
        let visible = IDS.map(|id| store.selected().references.plugins.iter().any(|p| p == id));
        let signals = Signals::load(plugins, visible);
        Ok(Self {
            dir: plugins.into(),
            store,
            editor,
            signals,
            panels: Panels::default(),
            visible,
            selected: usize::from(visible[1]),
            edit: true,
            code: false,
            focused: false,
            ctrl: false,
            all: false,
            bounds: [[0.; 4]; 2],
            screen: [1280., 800.],
            drag: None,
            down: false,
            status: None,
        })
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
            self.ctrl = false;
            self.panels.cancel()
        }
    }
    fn notice(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()))
    }
    fn mode(&mut self, edit: bool) {
        if self.editor.diagnostic().is_some() {
            self.notice("Fix KSS or press Esc to discard the draft");
            return;
        }
        self.edit = edit;
        self.drag = None;
        self.panels.cancel();
        self.down = false;
        self.all = false;
        self.signals.focus(self.focused && !edit)
    }
    fn restart(&mut self) {
        self.signals = Signals::load(&self.dir, self.visible);
        self.signals.focus(self.focused && !self.edit);
    }
    fn save(&mut self) -> Result<()> {
        if self.editor.diagnostic().is_some() {
            return Err("Fix the KSS draft before saving".into());
        }
        let id = self.store.selected().id;
        let mut refs = self.store.selected().references.clone();
        for (i, name) in IDS.iter().enumerate() {
            refs.plugins.retain(|s| s != name);
            if self.visible[i] {
                refs.plugins.push(name.to_string())
            }
        }
        self.store.set_kss(id, self.editor.source())?;
        self.store.set_references(id, refs)?;
        self.store.save()?;
        Ok(())
    }
    fn cycle(&mut self) -> Result<()> {
        self.save()?;
        let current = self.store.selected().id;
        let list = self.store.profiles();
        let i = list
            .iter()
            .position(|p| p.id == current)
            .ok_or("Unknown profile")?;
        let next = list[(i + 1) % list.len()].id;
        self.store.select(next)?;
        let editor = match Editor::new(&self.store.selected().kss) {
            Ok(e) => e,
            Err(e) => {
                self.store.select(current)?;
                return Err(e.into());
            }
        };
        if let Err(e) = self.store.save() {
            self.store.select(current)?;
            return Err(e.into());
        }
        self.editor = editor;
        self.visible = IDS.map(|id| {
            self.store
                .selected()
                .references
                .plugins
                .iter()
                .any(|p| p == id)
        });
        self.selected = usize::from(self.visible[1]);
        self.restart();
        Ok(())
    }
    fn command(&mut self, cmd: Command) -> Result<()> {
        let id = IDS[self.selected];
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
                self.visible = [true, true];
                self.restart()
            }
            Command::Undo => {
                self.editor.undo();
            }
            Command::Redo => {
                self.editor.redo();
            }
            Command::CycleProfile => self.cycle()?,
            Command::Code(code) => {
                if self.editor.diagnostic().is_none() {
                    self.code = code;
                    self.all = false
                }
            }
            Command::Select(s) => self.selected = usize::from(s == "keystrokes"),
            Command::Toggle(s) => {
                let i = usize::from(s == "keystrokes");
                self.visible[i] = !self.visible[i];
                self.restart()
            }
            Command::Set(prop, value) => self.editor.set(id, false, prop, &value)?,
        }
        Ok(())
    }
    fn panel(&mut self, c: Option<&mut Canvas>, p: [f32; 2], down: bool) -> Option<Command> {
        let selected = IDS[self.selected];
        let err = self.editor.diagnostic().map(ToString::to_string);
        let ui = Ui {
            selected,
            style: self.editor.style(selected, false),
            showing: self.visible,
            profile: &self.store.selected().name,
            source: self.editor.draft(),
            error: err.as_deref(),
            code: self.code,
        };
        if let Some(c) = c {
            self.panels.draw(c, &ui);
            None
        } else {
            self.panels.pointer(p, down, &ui)
        }
    }
    pub fn pointer(&mut self, pos: [f32; 2], down: bool) {
        if !self.edit {
            return;
        }
        let start = down && !self.down;
        self.down = down;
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
                if let Err(e) = self.editor.set_many(
                    IDS[self.selected],
                    false,
                    &[("x", &format!("{x}px")), ("y", &format!("{y}px"))],
                ) {
                    self.notice(e.to_string())
                }
                self.drag = None;
            }
            return;
        }
        if let Some(cmd) = self.panel(None, pos, down) {
            if let Err(e) = self.command(cmd) {
                self.notice(e.to_string())
            }
            return;
        }
        if !start || self.editor.diagnostic().is_some() {
            return;
        }
        for i in (0..2).rev() {
            let [x, y, w, h] = self.bounds[i];
            if self.visible[i] && pos[0] >= x && pos[0] < x + w && pos[1] >= y && pos[1] < y + h {
                self.selected = i;
                self.drag = Some(Drag {
                    delta: [pos[0] - x, pos[1] - y],
                    at: [x, y],
                });
                break;
            }
        }
    }
    pub fn key(&mut self, e: &KeyEvent) {
        let PhysicalKey::Code(k) = e.physical_key else {
            return;
        };
        let pressed = e.state.is_pressed();
        if matches!(k, K::ControlLeft | K::ControlRight) {
            self.ctrl = pressed;
            return;
        }
        if k == K::ShiftRight && pressed && !e.repeat {
            self.mode(!self.edit);
            return;
        }
        if k == K::Escape && pressed {
            if self.editor.diagnostic().is_some() {
                self.editor.discard_draft()
            } else if self.code && self.edit {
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
        if self.ctrl {
            let cmd = match k {
                K::KeyZ => Command::Undo,
                K::KeyY => Command::Redo,
                K::KeyS => Command::Save,
                K::KeyA if self.code => {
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
        if self.code {
            let mut source = self.editor.draft().to_owned();
            let text = match k {
                K::Backspace => "",
                K::Enter => "\n",
                _ => match &e.text {
                    Some(t) if !t.chars().any(char::is_control) => t.as_str(),
                    _ => return,
                },
            };
            if self.all {
                source.clear();
                self.all = false
            } else if k == K::Backspace {
                source.pop();
            }
            source.push_str(text);
            let _ = self.editor.edit(&source);
            return;
        }
        let style = self.editor.style(IDS[self.selected], false);
        let (field, val) = match k {
            K::ArrowUp => ("y", style.y - 1.),
            K::ArrowDown => ("y", style.y + 1.),
            K::ArrowLeft => ("x", style.x - 1.),
            K::ArrowRight => ("x", style.x + 1.),
            _ => return,
        };
        if let Err(e) = self.command(Command::Set(field, format!("{}px", val.max(0.)))) {
            self.notice(e.to_string())
        }
    }

    pub fn draw(&mut self, c: &mut Canvas) {
        c.backdrop();
        self.screen = [c.width, c.height];
        self.signals.update();
        let available = self.signals.available();
        for (i, id) in IDS.iter().enumerate() {
            if !self.visible[i] || !available[i] {
                self.bounds[i] = [0.; 4];
                continue;
            }
            let mut s = self.editor.style(id, false);
            if i == self.selected
                && let Some(d) = &self.drag
            {
                [s.x, s.y] = d.at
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
            let x = s.x.clamp(0., (c.width - w).max(0.));
            let y = s.y.clamp(0., (c.height - h).max(0.));
            self.bounds[i] = [x, y, w, h];
            if i == 0 {
                let value = self
                    .signals
                    .fps
                    .map_or_else(|| "– FPS".to_string(), |n| format!("{n} FPS"));
                tile(c, self.bounds[i], s, &value, px);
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
                    let on = self.signals.keys.unwrap_or(0) & (1 << j) != 0;
                    let k = self.editor.style(id, on);
                    let (bw, bh) = if j == 4 {
                        (w, unit * 0.55)
                    } else {
                        (unit, unit)
                    };
                    tile(c, [x + dx * step, y + dy * step, bw, bh], k, t, px);
                }
            }
            if self.edit && i == self.selected {
                for a in [x - 7., x + w + 6.] {
                    c.rect([a, y - 7., 1., h + 14.], 0., ORANGE);
                    for b in [y - 7., y + h + 6.] {
                        c.rect([a - 3., b - 3., 7., 7.], 0., ORANGE)
                    }
                }
                for b in [y - 7., y + h + 6.] {
                    c.rect([x - 7., b, w + 14., 1.], 0., ORANGE)
                }
            }
        }
        if self.edit {
            self.panel(Some(c), [0.; 2], false);
        }
        let msg = if self.visible.iter().zip(available).any(|(v, a)| *v && !a) {
            "Plugin missing or suspended"
        } else if self.edit {
            "HUD lab · Offline"
        } else {
            "HUD lab · Right Shift to edit"
        };
        c.rect([18., c.height - 45., 182., 28.], 6., [10, 15, 20, 223]);
        c.text([27., c.height - 38.], msg, 12., [255; 4]);
        if let Some((msg, t)) = &self.status
            && t.elapsed() < Duration::from_secs(3)
        {
            let w = (msg.chars().count() as f32 * 8. + 38.).min(c.width);
            c.rect([(c.width - w) / 2., 76., w, 30.], 8., [18, 20, 27, 254]);
            c.text([(c.width - w) / 2. + 10., 84.], msg, 13., [255; 4]);
        }
    }
}

fn tile(c: &mut Canvas, r: [f32; 4], s: Style, t: &str, size: f32) {
    let fade = |mut color: [u8; 4]| {
        color[3] = (f32::from(color[3]) * s.opacity).round() as u8;
        color
    };
    c.rect(r, s.border_radius * s.scale, fade(s.background));
    let [x, y, w, h] = r;
    let color = fade(s.color);
    if t.is_empty() {
        c.rect([x + w * 0.38, y + h * 0.46, w * 0.24, 3.], 1.5, color)
    } else {
        let tw = Canvas::measure(t, size);
        c.text([x + (w - tw) / 2., y + (h - size) / 2.], t, size, color);
    }
}
