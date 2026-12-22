//! The launcher without a window: data, the current theme and what actions do.
use crate::{
    launch::{self, Running},
    library::{Library, Result},
    themes,
};
use kestrel_interface::{Command, Ui, Value, theme::WindowSpec};
use std::{collections::BTreeMap, path::Path, rc::Rc};

/// Work that only the window can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    PickBuild,
    Started,
    /// Download and check the original game, then call `got`.
    Get(std::path::PathBuf),
    Open(std::path::PathBuf),
    NewTheme,
    Minimize,
    Maximize,
    Close,
}

/// The original game is being prepared, to start with this build and server.
struct Getting {
    build: u64,
    server: Option<u64>,
    percent: u8,
}

pub struct Desk {
    pub library: Library,
    pub ui: Ui,
    pub window: WindowSpec,
    /// The theme on screen. It differs from the saved choice when that one is broken.
    pub theme: String,
    pub notice: String,
    log: Option<std::path::PathBuf>,
    pub running: Option<Running>,
    getting: Option<Getting>,
    pub blur: bool,
    pub maximized: bool,
}

impl Desk {
    pub fn open(root: &Path) -> Result<Self> {
        let (library, notice) = Library::open(root)?;
        let mut notice = notice.unwrap_or_default();
        let mut id = library.saved.theme.clone();
        let theme = themes::load(root, &id).or_else(|e| {
            notice = format!("Your theme could not be used, so this is the default one. {e}");
            id = themes::DEFAULT.into();
            themes::load(root, &id)
        })?;
        let mut desk = Self {
            ui: Ui::new(
                Rc::new(theme),
                themes::SCREEN,
                library.data(),
                &BTreeMap::new(),
            ),
            window: WindowSpec {
                size: [0.; 2],
                least: [0.; 2],
                blur: false,
            },
            library,
            theme: id.clone(),
            notice,
            log: None,
            running: None,
            getting: None,
            blur: false,
            maximized: false,
        };
        desk.show(&id)?;
        Ok(desk)
    }

    /// Load a theme and put it on screen. Nothing changes if it has a problem.
    fn show(&mut self, id: &str) -> Result<()> {
        let theme = themes::load(&self.library.root, id)?;
        self.window = theme.window;
        let states = self
            .library
            .saved
            .states
            .get(id)
            .cloned()
            .unwrap_or_default();
        let states = states
            .into_iter()
            .filter_map(|(k, v)| Some((k, from_json(&v)?)))
            .collect();
        self.theme = id.into();
        self.ui = Ui::new(Rc::new(theme), themes::SCREEN, self.library.data(), &states);
        self.refresh();
        Ok(())
    }
    /// Keep the current theme's saved states.
    fn remember(&mut self) -> bool {
        let states: BTreeMap<_, _> = self
            .ui
            .saved()
            .into_iter()
            .filter_map(|(k, v)| Some((k, to_json(&v)?)))
            .collect();
        let all = &mut self.library.saved.states;
        if states.is_empty() || all.get(&self.theme) == Some(&states) {
            return false;
        }
        all.insert(self.theme.clone(), states);
        true
    }

    pub fn use_theme(&mut self, id: &str) -> Result<()> {
        self.remember();
        self.show(id)?;
        self.library.saved.theme = id.into();
        self.library.save()
    }
    /// A file in the current theme changed. Keep the working version if the new one fails.
    pub fn reload(&mut self) {
        let id = self.theme.clone();
        self.remember();
        self.notice = match self.show(&id) {
            Ok(()) => String::new(),
            Err(e) => format!("The last working version of this theme is still showing. {e}"),
        };
        self.refresh();
    }

    pub fn refresh(&mut self) {
        let mut data = self.library.data();
        let list = themes::list(&self.library.root, &self.theme);
        for (k, v) in [
            ("themes", list),
            (
                "running",
                (self.running.is_some() || self.getting.is_some()).into(),
            ),
            (
                "download",
                Value::map([
                    ("on", self.getting.is_some().into()),
                    (
                        "percent",
                        f64::from(self.getting.as_ref().map_or(0, |g| g.percent)).into(),
                    ),
                ]),
            ),
            ("notice", self.notice.as_str().into()),
            ("notice_log", self.log.is_some().into()),
            ("blur", self.blur.into()),
            ("maximized", self.maximized.into()),
        ] {
            data.insert(k.into(), v);
        }
        self.ui.calm = self.library.saved.calm;
        self.ui.set_data(data);
    }

    pub fn add_build(&mut self, program: &Path) {
        if let Err(e) = self.library.add_build(program) {
            self.notice = e;
        }
        self.refresh();
    }

    pub fn progress(&mut self, percent: u8) {
        if let Some(g) = &mut self.getting {
            g.percent = percent;
            self.refresh();
        }
    }
    /// The original game is ready, or could not be prepared. Returns whether it started.
    pub fn got(&mut self, game: Result<kestrel_stock::Game>) -> bool {
        let Some(g) = self.getting.take() else {
            return false;
        };
        let started = game.and_then(|game| {
            let list = &self.library.saved.builds;
            let build = list.iter().find(|b| b.id == g.build);
            let build = build.ok_or("That build was removed.")?;
            launch::start_official(&self.library, build, &game, g.server)
        });
        match started {
            Ok(run) => self.running = Some(run),
            Err(e) => self.notice = e,
        }
        self.refresh();
        self.running.is_some()
    }

    pub fn finished(&mut self, code: Option<i32>) {
        let Some(run) = self.running.take() else {
            return;
        };
        if code != Some(0) {
            let how = code.map_or("unexpectedly".into(), |c| format!("with code {c}"));
            self.notice = format!("{} closed {how}.", run.name);
            self.log = Some(run.log);
        }
        self.refresh();
    }

    /// Carry out what the theme asked for since the last call.
    pub fn work(&mut self) -> Vec<Ask> {
        let mut asks = Vec::new();
        let commands = self.ui.take_commands();
        if let Some(problem) = self.ui.take_problem() {
            self.notice = problem;
            self.refresh();
        }
        let busy = !commands.is_empty();
        for command in commands {
            if let Err(e) = self.act(&command, &mut asks) {
                self.notice = e;
                self.log = None;
            }
        }
        if busy {
            self.refresh();
        }
        if self.remember()
            && let Err(e) = self.library.save()
        {
            self.notice = e;
            self.refresh();
        }
        asks
    }

    fn act(&mut self, Command { name, args }: &Command, asks: &mut Vec<Ask>) -> Result<()> {
        match &**name {
            "play" | "join" => {
                if self.getting.is_some() {
                    return Err("Minecraft is still being prepared.".into());
                }
                if self.running.is_some() {
                    return Err("The game is already running.".into());
                }
                let server = args.first().and_then(Value::num).map(|n| n as u64);
                let official = self.library.build().filter(|b| b.official).map(|b| b.id);
                if let Some(build) = official {
                    launch::session(&self.library)?;
                    self.getting = Some(Getting {
                        build,
                        server,
                        percent: 0,
                    });
                    asks.push(Ask::Get(self.library.game_folder()));
                } else {
                    self.running = Some(launch::start(&self.library, server)?);
                    asks.push(Ask::Started);
                }
                self.notice.clear();
                self.log = None;
            }
            "build_add" => asks.push(Ask::PickBuild),
            "theme_use" => {
                self.use_theme(&args[0].text())?;
                asks.push(Ask::NewTheme);
            }
            "theme_copy" => {
                let id = themes::copy(&self.library.root, &args[0].text())?;
                self.use_theme(&id)?;
                let place = themes::location(&self.library.root, &id).unwrap_or_default();
                self.notice = format!(
                    "Edit {}. Changes show here as you save.",
                    place.join(kestrel_interface::theme::ENTRY).display()
                );
                asks.push(Ask::NewTheme);
            }
            "themes_open" => {
                let path = themes::open_folder(&self.library.root).map_err(|e| e.to_string())?;
                asks.push(Ask::Open(path));
            }
            "log_open" => asks.extend(self.log.clone().map(Ask::Open)),
            "notice_clear" => {
                self.notice.clear();
                self.log = None;
            }
            "window_minimize" => asks.push(Ask::Minimize),
            "window_maximize" => asks.push(Ask::Maximize),
            "window_close" => asks.push(Ask::Close),
            // Half-typed player names are normal. Only finished ones are saved.
            "player_set" => drop(self.library.apply(name, args)),
            _ => self.library.apply(name, args)?,
        }
        Ok(())
    }
}

fn to_json(v: &Value) -> Option<serde_json::Value> {
    Some(match v {
        Value::Bool(b) => (*b).into(),
        Value::Num(n) => serde_json::Number::from_f64(*n)?.into(),
        Value::Text(s) => (**s).into(),
        _ => return None,
    })
}
fn from_json(v: &serde_json::Value) -> Option<Value> {
    Some(match v {
        serde_json::Value::Bool(b) => (*b).into(),
        serde_json::Value::Number(n) => n.as_f64()?.into(),
        serde_json::Value::String(s) => s.as_str().into(),
        _ => return None,
    })
}
