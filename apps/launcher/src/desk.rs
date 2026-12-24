//! The launcher without a window: data, the current theme and what actions do.
use crate::{
    bring::Bring,
    designer::{self, Designer, Wanted},
    files::Work,
    last::Now,
    launch::{self, Checked, Running},
    library::{Library, Result},
    making::{self, Making},
    sources, themes,
};
use kestrel_account::{Account, Problem};
use kestrel_editor::{Editor, Out, Setup};
use kestrel_interface::{
    Command, Ui, Value,
    theme::{Picture, WindowSpec},
};
use kestrel_plugins::{About, Guest, about};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Set to stop waiting for the browser.
#[derive(Clone, Debug, Default)]
pub struct Stop(pub Arc<AtomicBool>);
impl PartialEq for Stop {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Work that only the window can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    PickBuild,
    PickPlugin,
    /// The file of a plugin that the player is making.
    PickOwn,
    /// Call `try_out` ten times a second until this is set.
    Try(Stop),
    /// A folder to import from, for `picked_folder`.
    PickFolder,
    /// A profile or theme that someone shared.
    PickShared,
    /// A picture for the theme that is being edited.
    PickPicture,
    /// Something that takes a while. Then call `worked`.
    Do(Work),
    /// Ask where to put a file with this name, and write it there.
    Save(String, Arc<Vec<u8>>),
    /// Show a file in its folder.
    Show(std::path::PathBuf),
    /// Download something from a source, then call `fetched`.
    Fetch(sources::Job),
    Started,
    /// Check the sign-in and the original game's files, then call `got`.
    Get(std::path::PathBuf, Option<Account>),
    /// Sign in with the browser, then call `signed`.
    SignIn(Stop),
    Open(std::path::PathBuf),
    /// A web page on one of the sites in `LINKS`.
    Link(String),
    NewTheme,
    Copy(String),
    /// Send the clipboard's text to the editor.
    Paste,
    Minimize,
    Maximize,
    Close,
}

/// Themes come from anyone, so they can only open pages on these sites.
const LINKS: [&str; 12] = [
    "www.facebook.com",
    "www.reddit.com",
    "minecraft.wiki",
    "www.minecraftforum.net",
    "www.minecraft.net",
    "minecraft.net",
    "help.minecraft.net",
    "feedback.minecraft.net",
    "bugs.mojang.com",
    "bugs-legacy.mojang.com",
    "shop.minecraft.net",
    "x.com",
];
fn safe_link(link: &str) -> bool {
    let rest = link.strip_prefix("https://").unwrap_or_default();
    let host = rest.split('/').next().unwrap_or_default();
    let plain = |c: char| c.is_ascii_alphanumeric() || "-._~/%#".contains(c);
    LINKS.contains(&host) && link.len() < 300 && rest.chars().all(plain)
}
/// 2026-12-17 as December 17, 2026.
fn long_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.split('-').map(str::parse::<usize>);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(y)), Some(Ok(m @ 1..=12)), Some(Ok(d))) => {
            format!("{} {d}, {y}", MONTHS[m - 1])
        }
        _ => date.into(),
    }
}

/// The original game is being prepared, to start with this build and server.
struct Getting {
    build: u64,
    server: Option<u64>,
    /// Start without plugins.
    safe: bool,
    percent: u8,
}

/// The last game didn't close the normal way.
struct Crash {
    profile: u64,
    safe: bool,
    minutes: u64,
    log: std::path::PathBuf,
    /// What themes without a place for crashes show.
    notice: String,
    /// Plugins turned on since a game last closed the normal way.
    plugins: Vec<String>,
}

/// A plugin that waits for the player to say yes.
struct Adding {
    file: String,
    found: Result<(Vec<u8>, About, Option<About>)>,
}

pub struct Desk {
    pub library: Library,
    pub ui: Ui,
    pub window: WindowSpec,
    /// The theme on screen. It differs from the saved choice when that one is broken.
    pub theme: String,
    /// The profile's choice that `theme` comes from.
    wanted: String,
    pub notice: String,
    /// A plugin's setting that takes the next key.
    listening: Option<String>,
    adding: Option<Adding>,
    making: Option<Making>,
    /// Which pack's settings are open. The list of packs shows without one.
    design: Option<Option<Designer>>,
    pub(crate) log: Option<std::path::PathBuf>,
    pub(crate) bring: Bring,
    pub running: Option<Running>,
    getting: Option<Getting>,
    crash: Option<Crash>,
    /// The browser is open for signing in.
    signing: Option<Stop>,
    pub blur: bool,
    pub maximized: bool,
    /// Someone holds a file over the window.
    pub dropping: bool,
    pub news: Vec<kestrel_stock::Story>,
    /// `loading`, `offline` or empty.
    pub news_state: &'static str,
    /// The picture behind the window and where it lies, for glass.
    pub desktop: Value,
    shot: Option<([i32; 2], String, Rc<Picture>)>,
    shots: u64,
    /// Open while the theme on screen is being edited.
    pub editor: Option<Editor>,
    /// What the editor last put in the theme's file.
    wrote: Option<String>,
}

impl Desk {
    pub fn open(root: &Path) -> Result<Self> {
        let (library, notice) = Library::open(root)?;
        let damaged = library.damaged.as_ref().map(|d| &d.0);
        let mut notice = notice.filter(|n| Some(n) != damaged).unwrap_or_default();
        let mut id = library.look.theme.clone();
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
                behind: false,
            },
            library,
            theme: id.clone(),
            wanted: String::new(),
            notice,
            listening: None,
            adding: None,
            making: None,
            design: None,
            log: None,
            bring: Bring::default(),
            running: None,
            getting: None,
            crash: None,
            signing: None,
            blur: false,
            maximized: false,
            dropping: false,
            news: kestrel_stock::old_news(&root.join("news.json")),
            news_state: "",
            desktop: Value::Null,
            shot: None,
            shots: 0,
            editor: None,
            wrote: None,
        };
        desk.wanted = desk.library.look.theme.clone();
        desk.show(&id)?;
        desk.look_back();
        desk.refresh();
        Ok(desk)
    }

    /// Load a theme and put it on screen. Nothing changes if it has a problem.
    fn show(&mut self, id: &str) -> Result<()> {
        let theme = themes::load(&self.library.root, id)?;
        self.editor = None;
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
        self.show_shot();
        self.refresh();
        Ok(())
    }
    pub fn shows_news(&self) -> bool {
        self.ui.theme().uses("news")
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
        self.library.look.theme = id.into();
        self.wanted = id.into();
        self.library.save_look()?;
        self.library.look_around();
        self.library.save()
    }
    /// Another profile is in use, so show its theme.
    fn follow(&mut self) -> Result<()> {
        self.remember();
        let id = self.library.look.theme.clone();
        self.wanted = id.clone();
        self.show(&id).or_else(|e| {
            self.show(themes::DEFAULT)?;
            Err(format!(
                "This profile's theme could not be used, so this is the default one. {e}"
            ))
        })
    }
    /// A file in the current theme changed. Keep the working version if the new one fails.
    pub fn reload(&mut self) {
        let id = self.theme.clone();
        let file = themes::location(&self.library.root, &id)
            .and_then(|f| fs::read_to_string(f.join(kestrel_interface::theme::ENTRY)).ok());
        // The editor's own saves are on screen already.
        if file.is_some() && file == self.wrote {
            return;
        }
        if let (Some(editor), Some(file)) = (&mut self.editor, &file) {
            return editor.adopt(file);
        }
        self.remember();
        self.notice = match self.show(&id) {
            Ok(()) => String::new(),
            Err(e) => format!("The last working version of this theme is still showing. {e}"),
        };
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.library.catch_up();
        let mut data = self.library.data();
        let list = themes::list(&self.library.root, &self.theme);
        // Crashes and damaged files show as a message where a theme has no
        // place of their own for them.
        let has = |name: &str| self.ui.theme().uses(name);
        let crash = self.crash.as_ref().filter(|_| !has("crash"));
        let damaged = self.library.damaged.as_ref().filter(|_| !has("damaged"));
        let (notice, log) = match (&*self.notice, crash, damaged) {
            ("", Some(crash), _) => (&*crash.notice, true),
            ("", None, Some(damaged)) => (&*damaged.0, false),
            (notice, ..) => (notice, self.log.is_some()),
        };
        let (notice, log) = (notice.to_string(), log);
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
            (
                "listening",
                self.listening.as_deref().unwrap_or_default().into(),
            ),
            ("account", self.library.who(self.signing.is_some())),
            ("notice", notice.as_str().into()),
            ("notice_log", log.into()),
            ("crash", self.crash_data()),
            (
                "news",
                self.news
                    .iter()
                    .map(|s| {
                        Value::map([
                            ("title", s.title.as_str().into()),
                            ("date", long_date(&s.date).as_str().into()),
                            ("kind", s.kind.as_str().into()),
                            ("text", s.text.lines().map(Value::from).collect()),
                            ("link", s.link.as_str().into()),
                        ])
                    })
                    .collect(),
            ),
            ("news_state", self.news_state.into()),
            ("desktop", self.desktop.clone()),
            ("blur", self.blur.into()),
            ("maximized", self.maximized.into()),
            ("dropping", self.dropping.into()),
            ("adding", self.adding_data()),
            (
                "making",
                self.making.as_ref().map(Making::data).unwrap_or_default(),
            ),
            (
                "design",
                match &self.design {
                    None => Value::Null,
                    Some(None) => designer::data(&self.packs()),
                    Some(Some(d)) => d.data(),
                },
            ),
        ] {
            data.insert(k.into(), v);
        }
        for (k, v) in self.bring_data() {
            data.insert(k.into(), v);
        }
        self.ui.calm = self.library.saved.calm;
        self.ui.set_data(data);
    }

    /// Keep a new picture of the desktop, whose corner is at `at`.
    pub fn set_desktop(&mut self, at: [i32; 2], picture: Picture) {
        self.shots += 1;
        let name = format!("{}{}", kestrel_interface::gpu::LIVE, self.shots);
        self.shot = Some((at, name, Rc::new(picture)));
        self.show_shot();
    }
    fn show_shot(&mut self) {
        if let Some((_, name, picture)) = &self.shot {
            self.ui.set_picture(name, picture.clone());
        }
    }
    /// Keep the picture still while the window moves over it.
    pub fn place_desktop(&mut self, window: [i32; 2], dpi: f32) {
        let Some((at, name, picture)) = &self.shot else {
            return;
        };
        let place = |v: f32| Value::from(f64::from(v / dpi));
        // How bright it is under the title bar, so text there can stand out.
        let (mut sum, mut count) = (0., 0.);
        for y in (2..40).step_by(6) {
            for x in (0..self.window.size[0] as i32).step_by(24) {
                let [x, y] = [x, y].map(|n| (n as f32 * dpi) as i32);
                let (x, y) = (x + window[0] - at[0], y + window[1] - at[1]);
                let (w, h) = (picture.width as i32, picture.height as i32);
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    let i = (y * w + x) as usize * 4;
                    let c = [0, 1, 2].map(|n| f64::from(picture.rgba[i + n]) / 255.);
                    sum += c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
                    count += 1.;
                }
            }
        }
        let light = if count > 0. { sum / count } else { 0. };
        self.desktop = Value::map([
            ("picture", name.as_str().into()),
            ("light", light.into()),
            ("x", place((at[0] - window[0]) as f32)),
            ("y", place((at[1] - window[1]) as f32)),
            ("w", place(picture.width as f32)),
            ("h", place(picture.height as f32)),
        ]);
        self.ui.set_datum("desktop", self.desktop.clone());
    }

    pub fn add_build(&mut self, program: &Path) {
        if let Err(e) = self.library.add_build(program) {
            self.notice = e;
        }
        self.refresh();
    }

    /// Someone chose or dropped a plugin. Show what it is before keeping it.
    pub fn add_plugin(&mut self, path: &Path) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let found = about::load(path).and_then(|bytes| {
            let (about, old) = self.library.check_plugin(&bytes)?;
            Ok((bytes, about, old))
        });
        self.notice.clear();
        self.log = None;
        let file = file.into_owned();
        self.adding = Some(Adding { file, found });
        // A theme without a place for the question gets the plugin, or a message.
        if !self.ui.theme().uses("adding") {
            self.take_plugin();
        }
        self.refresh();
    }
    fn take_plugin(&mut self) {
        let Some(Adding { file, found }) = self.adding.take() else {
            return;
        };
        let done = found.and_then(|(bytes, ..)| self.library.add_plugin(&bytes, true));
        self.notice = match done {
            Ok(name) if self.running.is_some() => {
                format!("{name} is on. The open game shows it too.")
            }
            Ok(name) => format!("{name} is on."),
            Err(e) => format!("{file} can't be added. {e}"),
        };
    }
    fn adding_data(&self) -> Value {
        let Some(Adding { file, found }) = &self.adding else {
            return Value::Null;
        };
        let (_, new, old) = match found {
            Ok(found) => found,
            Err(e) => {
                return Value::map([
                    ("problem", e.as_str().into()),
                    ("file", file.as_str().into()),
                ]);
            }
        };
        let number = |a: &About| match &*a.version {
            "" => "a version without a number".to_string(),
            v => v.to_string(),
        };
        let sees = about::sees(&new.reads, &new.changes);
        Value::map([
            ("problem", "".into()),
            ("file", file.as_str().into()),
            ("name", new.name.as_str().into()),
            ("note", new.note.as_str().into()),
            ("version", new.version.as_str().into()),
            ("author", new.author.as_str().into()),
            ("sees", sees.as_str().into()),
            (
                "old",
                old.as_ref().map(number).unwrap_or_default().as_str().into(),
            ),
            (
                "more",
                old.as_ref().is_some_and(|o| about::grew(new, o)).into(),
            ),
        ])
    }

    /// The player is making this plugin. Load it now and after every build.
    pub fn make(&mut self, file: &Path) -> Vec<Ask> {
        let making = Making::new(file);
        let stop = making.stop.clone();
        self.making = Some(making);
        self.notice.clear();
        self.refresh();
        vec![Ask::Try(stop)]
    }
    /// Load a new build, and run the one that works once.
    pub fn try_out(&mut self) {
        let Some(making) = &mut self.making else {
            return;
        };
        if let Some(built) = making.next() {
            // The version from before all of this is kept, and not every build.
            let first = making.builds == 0;
            let library = &mut self.library;
            making.load(built.and_then(|bytes| {
                let guest = Guest::new(library.check_plugin(&bytes)?.0, &bytes)?;
                library.add_plugin(&bytes, first)?;
                Ok(guest)
            }));
            self.refresh();
        }
        if let Some(making) = &mut self.making {
            let numbers = making.about().map(|a| self.library.numbers(a));
            making.run(&numbers.unwrap_or_default());
            let data = making.data();
            self.ui.set_datum("making", data);
        }
    }
    /// Where the game keeps shader packs.
    fn packs(&self) -> std::path::PathBuf {
        self.library.play_folder().join("shaders")
    }
    fn designer(&mut self) -> Result<&mut Designer> {
        let open = self.design.as_mut().and_then(Option::as_mut);
        open.ok_or("Open a shader pack first.".into())
    }
    fn design(&mut self, name: &str, args: &[Value], asks: &mut Vec<Ask>) -> Result<()> {
        let word = |i: usize| args[i].text().to_string();
        let count = |i: usize| args[i].num().unwrap_or(0.).max(0.) as usize;
        match name {
            "design_packs" => self.design = Some(None),
            "design_new" => self.design = Some(Some(Designer::create(&self.packs())?)),
            "design_open" => {
                self.design = Some(Some(Designer::open(&self.packs(), &word(0))?));
            }
            "design_close" => self.design = None,
            "design_page" => self.designer()?.show(count(0)),
            "design_page_add" => self.designer()?.add_page(&word(0))?,
            "design_page_remove" => self.designer()?.remove_page()?,
            "design_move" => self.designer()?.carry(&word(0), count(1))?,
            "design_put" => self.designer()?.put(&Wanted {
                id: word(0),
                label: word(1),
                kind: word(2),
                low: word(3),
                high: word(4),
                step: word(5),
                choices: word(6),
                when: word(7),
            })?,
            "design_remove" => self.designer()?.remove(&word(0))?,
            "design_save" => {
                self.designer()?.save()?;
                self.notice = "The settings are saved. An open game takes them over.".into();
            }
            "design_file" => asks.push(Ask::Show(self.designer()?.file().into())),
            _ => {}
        }
        Ok(())
    }
    /// A source or a plugin from one arrived, or didn't.
    pub fn fetched(&mut self, done: sources::Done) {
        self.notice = match done {
            sources::Done::Lists(all) => self.library.sources.listed(all),
            sources::Done::Plugin {
                source,
                offer,
                bytes,
            } => {
                self.library.sources.arrived(&source, &offer.id);
                let name = &offer.name;
                match bytes.and_then(|b| self.library.install(&source, &offer, &b)) {
                    Ok(say) => say,
                    Err(e) => format!("{name} can't be added. {e}"),
                }
            }
        };
        self.log = None;
        self.refresh();
    }
    /// Whether the next key goes to a plugin's setting.
    pub fn listening(&self) -> bool {
        self.listening.is_some()
    }
    /// Use a key, numbered the way the game does. Escape keeps the old one, and
    /// Delete or Backspace leaves the setting without one.
    pub fn heard(&mut self, code: i32) {
        let Some(id) = self.listening.take() else {
            return;
        };
        if code != 1 {
            let code = if matches!(code, 14 | 211) { 0 } else { code };
            if let Err(e) = self.library.set_key(&id, code) {
                self.notice = e;
            }
        }
        self.refresh();
    }

    fn stop_signing(&mut self) {
        if let Some(stop) = self.signing.take() {
            stop.0.store(true, Ordering::Relaxed);
        }
    }
    /// The browser came back. Answers to an attempt that was stopped don't count.
    pub fn signed(&mut self, from: &Stop, done: kestrel_account::Result<Account>) -> bool {
        if self.signing.as_ref() != Some(from) {
            return false;
        }
        self.signing = None;
        self.log = None;
        self.notice = match done {
            Ok(account) => {
                let hello = format!("You're signed in as {}.", account.name());
                self.library.sign_in(account).err().unwrap_or(hello)
            }
            Err(Problem::Cancelled) => String::new(),
            Err(e) => e.to_string(),
        };
        self.refresh();
        true
    }

    pub fn progress(&mut self, percent: u8) {
        if let Some(g) = &mut self.getting {
            g.percent = percent;
            self.refresh();
        }
    }
    /// The original game is ready, or could not be prepared. Returns whether it started.
    pub fn got(&mut self, checked: Checked, game: Result<kestrel_stock::Game>) -> bool {
        let Some(g) = self.getting.take() else {
            return false;
        };
        let game = match checked {
            // Signing out meanwhile wins.
            Checked::Renewed(_) if self.library.account.is_none() => game,
            Checked::Renewed(account) => {
                self.notice = self.library.sign_in(account).err().unwrap_or_default();
                game
            }
            Checked::Ended(e) => {
                let gone = self.library.sign_out();
                gone.and(Err(e))
            }
            Checked::Failed(e) => Err(e),
            Checked::Offline => {
                self.notice =
                    "Microsoft can't be reached. Single player works, but servers may refuse you."
                        .into();
                game
            }
            Checked::Same => game,
        };
        let started = game.and_then(|game| {
            let list = &self.library.saved.builds;
            let build = list.iter().find(|b| b.id == g.build);
            let build = build.ok_or("That build was removed.")?;
            launch::start_official(&self.library, build, &game, g.server, g.safe)
        });
        match started {
            Ok(run) => {
                self.running = Some(run);
                self.crash = None;
            }
            Err(e) => self.notice = e,
        }
        self.refresh();
        self.running.is_some()
    }

    /// The game is over. Returns whether another theme shows, like `come_back`.
    pub fn finished(&mut self, code: Option<i32>) -> bool {
        let Some(run) = self.running.take() else {
            return false;
        };
        let how = code.map_or("unexpectedly".into(), |c| format!("with code {c}"));
        let say = format!("{} closed {how}.", run.name);
        // The game may have switched to another profile.
        let other = self.come_back();
        if run.official {
            self.over(code == Some(0), say, run.log);
        } else if code != Some(0) {
            self.notice = say;
            self.log = Some(run.log);
        }
        self.refresh();
        other
    }
    /// The player is back in the launcher. Returns whether another theme shows.
    pub fn come_back(&mut self) -> bool {
        if self.editor.is_some() {
            return false;
        }
        if let Err(e) = self.library.come_back() {
            self.notice = e;
        }
        let other = self.library.look.theme != self.wanted;
        if other && let Err(e) = self.follow() {
            self.notice = e;
        }
        self.refresh();
        other
    }
    /// Take note of how the original game ended.
    fn over(&mut self, well: bool, notice: String, log: std::path::PathBuf) {
        let last = self.library.last_game().1;
        let plugins = self.library.game_over(well).unwrap_or_else(|e| {
            self.notice = e;
            Vec::new()
        });
        self.crash = (!well).then_some(Crash {
            profile: last.profile,
            safe: last.safe,
            minutes: last.minutes(&log),
            log,
            notice,
            plugins,
        });
    }
    /// Find out how a game ended that this launcher didn't wait for.
    fn look_back(&mut self) {
        let (now, last) = self.library.last_game();
        if self.running.is_none() && now == Now::Crashed {
            let log = launch::log(&self.library, last.build);
            let say = "Minecraft closed unexpectedly the last time.";
            self.over(false, say.into(), log);
        }
    }
    fn crash_data(&self) -> Value {
        // It is out of the way while another game starts, and back if that fails.
        let Some(crash) = self.crash.as_ref().filter(|_| self.getting.is_none()) else {
            return Value::Null;
        };
        let name = self.library.profile_name(crash.profile);
        let plugins = crash.plugins.iter().map(|p| Value::from(p.as_str()));
        let names = match crash.plugins.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => String::new(),
        };
        Value::map([
            ("profile", name.unwrap_or_default().into()),
            ("safe", crash.safe.into()),
            ("minutes", (crash.minutes as f64).into()),
            ("plugins", plugins.collect()),
            ("names", names.as_str().into()),
        ])
    }

    /// Edit the theme on screen. One that ships with Kestrel is copied first.
    pub fn edit(&mut self) -> Result<()> {
        if self.editor.is_some() {
            return Ok(());
        }
        if themes::location(&self.library.root, &self.theme).is_none() {
            let id = themes::copy(&self.library.root, &self.theme)?;
            self.use_theme(&id)?;
        }
        let place = themes::location(&self.library.root, &self.theme);
        let place = place.ok_or("This theme can't be edited.")?;
        let text = fs::read_to_string(place.join(kestrel_interface::theme::ENTRY))
            .map_err(|e| format!("Could not open the theme. {e}"))?;
        self.notice.clear();
        self.refresh();
        let setup = Setup {
            pack: false,
            folder: place.clone(),
            title: self.theme.strip_prefix("my/").unwrap_or(&self.theme),
            text: &text,
            first: themes::origin(&self.theme),
            read: Box::new(move |name| fs::read(place.join(name))),
            contract: themes::CONTRACT,
            simple: false,
            windowed: true,
        };
        self.editor = Some(Editor::new(setup, &mut self.ui)?);
        Ok(())
    }
    /// Use a picture in the theme that is being edited.
    pub fn bring_picture(&mut self, file: &std::path::Path) {
        if let Some(editor) = &mut self.editor {
            editor.bring(&mut self.ui, file);
        }
    }
    fn write(&self, text: &str) -> Result<()> {
        let place = themes::location(&self.library.root, &self.theme);
        let place = place.ok_or("This theme can't be changed.")?;
        let failed = |e: &dyn std::fmt::Display| format!("Could not save the theme. {e}");
        // Replace the file in one step, so a crash can't leave half of it.
        let mut file = tempfile::NamedTempFile::new_in(&place).map_err(|e| failed(&e))?;
        file.write_all(text.as_bytes()).map_err(|e| failed(&e))?;
        file.persist(place.join(kestrel_interface::theme::ENTRY))
            .map_err(|e| failed(&e))?;
        Ok(())
    }
    /// Carry out what the editor asked for since the last call.
    fn edited(&mut self) -> Vec<Ask> {
        let mut asks = Vec::new();
        let list = self.editor.as_mut().map(Editor::take).unwrap_or_default();
        for out in list {
            match out {
                Out::Save(text) => {
                    let saved = self.write(&text);
                    self.wrote = Some(text);
                    if let (Err(e), Some(editor)) = (saved, &mut self.editor) {
                        editor.say(e);
                    }
                }
                Out::Copy(text) => asks.push(Ask::Copy(text)),
                Out::Paste => asks.push(Ask::Paste),
                Out::Picture => asks.push(Ask::PickPicture),
                Out::Minimize => asks.push(Ask::Minimize),
                Out::Maximize => asks.push(Ask::Maximize),
                Out::Close => self.close_editor(),
            }
        }
        asks
    }
    /// Stop editing and keep every change.
    pub fn close_editor(&mut self) {
        if let Some(mut editor) = self.editor.take() {
            editor.finish(&mut self.ui);
            for out in editor.take() {
                if let Out::Save(text) = out {
                    if let Err(e) = self.write(&text) {
                        self.notice = e;
                    }
                    self.wrote = Some(text);
                }
            }
            self.refresh();
        }
    }

    /// Carry out what the theme asked for since the last call.
    pub fn work(&mut self) -> Vec<Ask> {
        if self.editor.is_some() {
            return self.edited();
        }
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

    pub fn act(&mut self, Command { name, args }: &Command, asks: &mut Vec<Ask>) -> Result<()> {
        // Made-up values and settings that are being designed look like any
        // other setting to a theme.
        if let Some(how) = name.strip_prefix("option_") {
            let id = args[0].text().to_string();
            let value = args.get(1).cloned().unwrap_or_default();
            if let Some(id) = id.strip_prefix(making::START) {
                match (&mut self.making, how) {
                    (Some(m), "type") => m.typed(id, &value.text()),
                    (Some(m), _) => m.set(id, &value),
                    _ => {}
                }
                return Ok(());
            }
            if let Some(id) = id.strip_prefix(designer::START) {
                return self.designer()?.set(id, how, &value);
            }
        }
        match &**name {
            "plugin_take" => {
                self.take_plugin();
                self.log = None;
            }
            "plugin_leave" => self.adding = None,
            "making_pick" => asks.push(Ask::PickOwn),
            "making_stop" => self.making = None,
            design if design.starts_with("design_") => self.design(design, args, asks)?,
            "play" | "play_safe" | "join" => {
                if self.getting.is_some() {
                    return Err("Minecraft is still being prepared.".into());
                }
                if self.running.is_some() {
                    return Err("The game is already running.".into());
                }
                self.library.list_profiles()?;
                let safe = &**name == "play_safe";
                let server = args.first().and_then(Value::num).map(|n| n as u64);
                let official = self.library.build().filter(|b| b.official).map(|b| b.id);
                if let Some(build) = official {
                    launch::session(&self.library)?;
                    self.getting = Some(Getting {
                        build,
                        server,
                        safe,
                        percent: 0,
                    });
                    let account = self.library.account.clone();
                    asks.push(Ask::Get(self.library.game_folder(), account));
                } else {
                    self.running = Some(launch::start(&self.library, server, safe)?);
                    self.crash = None;
                    asks.push(Ask::Started);
                }
                self.notice.clear();
                self.log = None;
            }
            "crash_clear" => self.crash = None,
            "damaged_open" => {
                let place = self.library.damaged.as_ref().map(|d| d.1.clone());
                asks.extend(place.map(Ask::Open));
            }
            "damaged_clear" => self.library.damaged = None,
            "backups_open" => {
                let path = self.library.root.join(kestrel_store::own::BACKUPS);
                fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                asks.push(Ask::Open(path));
            }
            "sign_in" => {
                self.stop_signing();
                let stop = Stop::default();
                self.signing = Some(stop.clone());
                self.notice.clear();
                asks.push(Ask::SignIn(stop));
            }
            "sign_cancel" => self.stop_signing(),
            "sign_out" => {
                self.stop_signing();
                self.library.sign_out()?;
            }
            "build_add" => asks.push(Ask::PickBuild),
            "plugin_add" => asks.push(Ask::PickPlugin),
            "source_add" => {
                let job = self.library.sources.add(&args[0].text())?;
                asks.push(Ask::Fetch(job));
            }
            "source_refresh" => asks.extend(self.library.sources.refresh().map(Ask::Fetch)),
            "source_get" => {
                let job = self
                    .library
                    .sources
                    .order(&args[0].text(), &args[1].text())?;
                asks.extend(job.map(Ask::Fetch));
            }
            "key_listen" => {
                let id = args[0].text().to_string();
                self.listening = self.library.takes_key(&id).then_some(id);
            }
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
            "theme_edit" => {
                self.edit()?;
                asks.push(Ask::NewTheme);
            }
            "themes_open" => {
                let path = themes::open_folder(&self.library.root).map_err(|e| e.to_string())?;
                asks.push(Ask::Open(path));
            }
            "link_open" => {
                let link = args[0].text().to_string();
                if !safe_link(&link) {
                    return Err("This theme's link goes to a site Kestrel doesn't open.".into());
                }
                asks.push(Ask::Link(link));
            }
            "log_open" => {
                let crash = self.crash.as_ref().map(|c| c.log.clone());
                asks.extend(self.log.clone().or(crash).map(Ask::Open));
            }
            "notice_clear" => {
                // What shows is the message, or else what stands in for one.
                if self.notice.is_empty() {
                    let has = |name: &str| self.ui.theme().uses(name);
                    let (crash, damaged) = (has("crash"), has("damaged"));
                    if !crash && self.crash.is_some() {
                        self.crash = None;
                    } else if !damaged {
                        self.library.damaged = None;
                    }
                }
                self.notice.clear();
                self.log = None;
            }
            "window_minimize" => asks.push(Ask::Minimize),
            "window_maximize" => asks.push(Ask::Maximize),
            "window_close" => asks.push(Ask::Close),
            // Half-typed player names are normal. Only finished ones are saved.
            "player_set" => drop(self.library.apply(name, args)),
            _ => {
                let theme = self.library.look.theme.clone();
                if self.bring(name, args, asks)? {
                    if self.library.look.theme != theme {
                        asks.push(Ask::NewTheme);
                        self.follow()?;
                    }
                    return Ok(());
                }
                let done = self.library.apply(name, args);
                if done.is_ok() {
                    match &**name {
                        "rule_set" => self.notice = "The rule is saved.".into(),
                        "rule_remove" => self.notice = "The rule is removed.".into(),
                        _ => {}
                    }
                }
                if self.library.look.theme != self.wanted {
                    asks.push(Ask::NewTheme);
                    return done.and(self.follow());
                }
                done?;
            }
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

#[test]
fn only_known_sites_open() {
    for link in [
        "https://www.minecraft.net/en-us/article/minecraft-java-edition-26-4-1",
        "https://bugs.mojang.com/browse/MC-1",
    ] {
        assert!(safe_link(link), "{link}");
    }
    for link in [
        "http://www.minecraft.net/",
        "https://example.com/www.minecraft.net",
        "https://www.minecraft.net@example.com/",
        "https://www.minecraft.net/\" & calc",
        "file:///C:/Windows",
        "",
    ] {
        assert!(!safe_link(link), "{link}");
    }
    assert_eq!(long_date("2026-12-17"), "December 17, 2026");
}
