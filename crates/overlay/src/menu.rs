//! In-game menus. Their look comes from a theme's game.kui file.
use crate::options::{Options, Result};
use kestrel_interface::{
    Contract, Theme, Ui, Value,
    gpu::Renderer,
    theme::read_from,
    ui::{Pointer, Press},
};
use std::{io, path::Path, rc::Rc};

pub const FILE: &str = "game.kui";
const SCREEN: &str = "game";
const CONTRACT: Contract = Contract {
    data: &[
        "world", "status", "message", "options", "shader", "calm", "more", "looks",
    ],
    actions: &[
        ("resume", 0),
        ("respawn", 0),
        ("quit", 0),
        ("save", 0),
        ("discard", 0),
        ("more", 0),
        ("option_press", 1),
        ("option_choose", 2),
        ("option_slide", 2),
        ("shader_pack", 1),
        ("shader_preset", 1),
        ("options_reset", 0),
    ],
};
pub(crate) const SHIPPED: &[(&str, &[u8])] = &[
    ("hud.kui", include_bytes!("../../../themes/kestrel/hud.kui")),
    (FILE, include_bytes!("../../../themes/kestrel/game.kui")),
    (
        "Manrope.ttf",
        include_bytes!("../../../themes/kestrel/Manrope.ttf"),
    ),
];

/// What only the game itself can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Resume,
    Respawn,
    Quit,
    Save,
    Discard,
    /// Open the menu the game came with.
    More,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nobody has played yet since the game opened.
    #[default]
    Ready,
    Paused,
    Dead,
    /// Typed commands are being read in the terminal.
    Terminal,
    SaveFailed,
}

/// What the menu shows about the open world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub player: String,
    pub mode: String,
    pub seed: Option<i64>,
    pub status: Status,
}

pub struct Menu {
    ui: Ui,
    renderer: Renderer,
    message: String,
    /// Whether the game has a menu of its own to open.
    pub more: bool,
    /// Whether Kestrel can draw the world here, so its looks have an effect.
    pub looks: bool,
}

fn shipped(file: &str, contract: Contract) -> Result<Theme> {
    let read = |name: &str| {
        let file = SHIPPED.iter().find(|f| f.0 == name);
        file.map(|f| f.1.to_vec())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    };
    Theme::load_file(file, read, contract)
}

/// Load one of a theme's in-game files. Themes without it use Kestrel's.
pub(crate) fn load(
    folder: Option<&Path>,
    file: &str,
    screen: &str,
    contract: Contract,
) -> Result<(Theme, String)> {
    let Some(folder) = folder.filter(|f| f.join(file).is_file()) else {
        return Ok((shipped(file, contract)?, String::new()));
    };
    match Theme::load_file(file, |name| read_from(folder, name), contract) {
        Ok(theme) if theme.has_screen(screen) => Ok((theme, String::new())),
        Ok(_) => Ok((
            shipped(file, contract)?,
            format!("{file} needs a screen called {screen}."),
        )),
        Err(e) => Ok((shipped(file, contract)?, e)),
    }
}
fn theme(folder: Option<&Path>) -> Result<(Theme, String)> {
    load(folder, FILE, SCREEN, CONTRACT)
}

/// The theme folder Kestrel's launcher chose, when it started this game.
pub fn chosen_theme() -> Option<std::path::PathBuf> {
    let file = std::env::var_os("KESTREL_LAUNCH")?;
    let bytes = std::fs::read(file).ok()?;
    let details: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(details.get("theme")?.as_str()?.into())
}

fn data(
    info: &Info,
    message: &str,
    options: &Options,
) -> std::collections::BTreeMap<String, Value> {
    let status = match info.status {
        Status::Ready => "ready",
        Status::Paused => "paused",
        Status::Dead => "dead",
        Status::Terminal => "terminal",
        Status::SaveFailed => "save_failed",
    };
    let seed = info.seed.map_or(String::new(), |s| s.to_string());
    let world = Value::map([
        ("player", info.player.as_str().into()),
        ("mode", info.mode.as_str().into()),
        ("seed", seed.as_str().into()),
    ]);
    let own = [
        ("world".into(), world),
        ("status".into(), status.into()),
        ("message".into(), message.into()),
        ("more".into(), false.into()),
        ("looks".into(), true.into()),
    ];
    own.into_iter().chain(options.data()).collect()
}

impl Menu {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: wgpu::TextureFormat,
        folder: Option<&Path>,
        options: &Options,
    ) -> Result<Self> {
        let (theme, message) = theme(folder)?;
        let first = data(&Info::default(), &message, options);
        Ok(Self {
            ui: Ui::new(Rc::new(theme), SCREEN, first, &Default::default()),
            renderer: Renderer::new(device, queue, output),
            message,
            more: false,
            looks: true,
        })
    }

    pub fn say(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }
    /// Go back to the first page, for the next time the menu opens.
    pub fn rewind(&mut self) {
        self.ui.set_state("page", "".into());
        self.ui.pointer_moved(None);
    }

    /// Bring the menu up to date. `now` is in seconds and `size` in logical pixels.
    pub fn update(&mut self, now: f64, size: [f32; 2], info: &Info, options: &Options) {
        self.ui.calm = options.on("calm");
        let mut now_shown = data(info, &self.message, options);
        now_shown.insert("more".into(), self.more.into());
        now_shown.insert("looks".into(), self.looks.into());
        self.ui.set_data(now_shown);
        self.ui.update(now, size);
    }
    /// Whether another frame would look different.
    pub fn moving(&self) -> bool {
        self.ui.moving()
    }
    /// Draw over `behind`, a finished frame that was already submitted.
    pub fn draw(
        &mut self,
        dpi: f32,
        size: [u32; 2],
        behind: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) {
        self.renderer
            .draw_over(&mut self.ui, dpi, size, Some(behind), output);
    }

    pub fn cursor(&self) -> Pointer {
        self.ui.cursor()
    }
    pub fn pointer_moved(&mut self, at: Option<[f32; 2]>) {
        self.ui.pointer_moved(at);
    }
    pub fn pointer(&mut self, down: bool) {
        if down {
            self.ui.pointer_down();
        } else {
            self.ui.pointer_up();
        }
    }
    pub fn wheel(&mut self, y: f32) {
        self.ui.wheel(0., y);
    }
    /// A pressed key by its lowercase name, such as "escape" or "arrowup".
    pub fn key(&mut self, name: &str, shift: bool, repeat: bool) {
        let press = match name {
            "tab" => Press::Tab { back: shift },
            "arrowup" => Press::Up,
            "arrowdown" => Press::Down,
            "arrowleft" => Press::Left { select: false },
            "arrowright" => Press::Right { select: false },
            "home" => Press::Home { select: false },
            "end" => Press::End { select: false },
            // Holding a key must not press a button over and over.
            _ if repeat => return,
            "enter" => Press::Enter,
            "space" => Press::Space,
            _ => {
                self.ui.shortcut(name);
                return;
            }
        };
        self.ui.press(press);
    }

    /// Apply changed settings and return what the game has to do.
    pub fn work(&mut self, options: &mut Options) -> Vec<Ask> {
        if let Some(problem) = self.ui.take_problem() {
            self.message = problem;
        }
        let mut asks = Vec::new();
        for command in self.ui.take_commands() {
            let text = |i: usize| command.args[i].text().to_string();
            match &*command.name {
                "resume" => asks.push(Ask::Resume),
                "respawn" => asks.push(Ask::Respawn),
                "quit" => asks.push(Ask::Quit),
                "save" => asks.push(Ask::Save),
                "discard" => asks.push(Ask::Discard),
                "more" => asks.push(Ask::More),
                "option_press" => options.press(&text(0)),
                "option_choose" => options.choose(&text(0), &text(1)),
                "option_slide" => options.slide(&text(0), command.args[1].num().unwrap_or(0.)),
                "shader_pack" => options.choose_pack(&text(0)),
                "shader_preset" => options.preset(&text(0)),
                "options_reset" => options.reset(),
                _ => {}
            }
        }
        asks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Walk {
        ui: Ui,
        options: Options,
        info: Info,
        now: f64,
    }
    impl Walk {
        fn new(dir: &Path) -> Self {
            let (options, _) = Options::open(&dir.join("options.json"), 70.).unwrap();
            let info = Info {
                player: "Guest".into(),
                mode: "Survival".into(),
                seed: Some(12345),
                status: Status::Paused,
            };
            let theme = Rc::new(shipped(FILE, CONTRACT).unwrap());
            let first = data(&info, "", &options);
            let mut w = Self {
                ui: Ui::new(theme, SCREEN, first, &Default::default()),
                options,
                info,
                now: 0.,
            };
            w.wait();
            w
        }
        fn wait(&mut self) {
            for _ in 0..5 {
                self.now += 2.;
                self.ui.set_data(data(&self.info, "", &self.options));
                self.ui.update(self.now, [1280., 720.]);
            }
            assert!(!self.ui.moving(), "The menu never settles");
        }
        fn point(&mut self, name: &str, at: f32) {
            let list = self.ui.controls();
            let found = list.iter().find(|c| c.0 == name).map(|c| c.2);
            let names: Vec<_> = list.iter().map(|c| &c.0).collect();
            let a = found.unwrap_or_else(|| panic!("No {name:?} in {names:?}"));
            self.ui
                .pointer_moved(Some([a.x + a.w * at, a.y + a.h / 2.]));
        }
        fn click(&mut self, name: &str) -> Vec<String> {
            self.point(name, 0.5);
            self.ui.pointer_down();
            self.ui.pointer_up();
            self.done()
        }
        /// Same routing as Menu::work, without needing a graphics device.
        fn done(&mut self) -> Vec<String> {
            let mut out = Vec::new();
            for c in self.ui.take_commands() {
                let text = c.args.first().map(|a| a.text().to_string());
                match (&*c.name, text) {
                    ("option_press", Some(id)) => self.options.press(&id),
                    ("option_slide", Some(id)) => {
                        self.options.slide(&id, c.args[1].num().unwrap());
                    }
                    ("shader_preset", Some(id)) => self.options.preset(&id),
                    _ => out.push(c.name.to_string()),
                }
            }
            self.wait();
            out
        }
    }

    #[test]
    fn every_menu_setting_can_be_reached_and_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        assert_eq!(w.click("Resume"), ["resume"]);
        assert_eq!(w.click("Save and quit"), ["quit"]);
        w.click("Settings");
        w.point("Field of view", 0.999);
        w.ui.pointer_down();
        w.done();
        assert_eq!(w.options.lens("fov"), 120.);
        // Dragging keeps hold of the slider, even outside of it.
        w.ui.pointer_moved(Some([0., 0.]));
        w.done();
        assert_eq!(w.options.lens("fov"), 30.);
        w.ui.pointer_up();
        w.done();
        w.ui.press(Press::Right { select: false });
        w.done();
        assert_eq!(w.options.lens("fov"), 31.);
        assert!(!w.options.shaders());
        w.click("Balanced");
        assert!(w.options.shaders());
        w.click("Light and shadow");
        w.click("Sun and moon shadows, on");
        assert_eq!(w.options.lens("shadows"), 0.);
        w.click("Game");
        w.click("Invert vertical look, off");
        assert!(w.options.on("invert"));
    }

    #[test]
    fn escape_steps_back_and_then_returns_to_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.click("Settings");
        assert!(w.ui.shortcut("escape"));
        assert!(w.done().is_empty());
        w.ui.shortcut("escape");
        assert_eq!(w.done(), ["resume"]);
        // Nobody can walk away from a failed save or a death by accident.
        for (status, button, ask) in [
            (Status::Dead, "Respawn", "respawn"),
            (Status::SaveFailed, "Try again", "save"),
        ] {
            w.info.status = status;
            w.wait();
            w.ui.shortcut("escape");
            assert!(w.done().is_empty());
            assert_eq!(w.click(button), [ask]);
        }
    }

    #[test]
    fn a_broken_theme_falls_back_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        assert!(theme(Some(dir.path())).unwrap().1.is_empty());
        std::fs::write(
            dir.path().join(FILE),
            "theme { api: 1 name: \"x\" } nonsense",
        )
        .unwrap();
        let (used, why) = theme(Some(dir.path())).unwrap();
        assert!(used.has_screen(SCREEN) && !why.is_empty());
    }
}
