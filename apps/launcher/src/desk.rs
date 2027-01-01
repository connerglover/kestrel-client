//! The launcher without a window: data, the current theme and what actions do.
use crate::{
    bring::Bring,
    control::{Control, Line, State},
    designer::{self, Designer, Wanted},
    files::Work,
    flight::{self, Flight, Moment, Start},
    home::{self, Home},
    last::Now,
    launch::{self, Checked, Ready, Running, Way},
    library::{Library, Result, Taken},
    making::{self, Making},
    shortcut, sources,
    talks::Talks,
    themes,
    update::Updates,
    why::Left,
};
use kestrel_account::{Account, Problem};
use kestrel_editor::{Editor, Out, Setup};
use kestrel_interface::{
    Command, Ui, Value, Words,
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
    time::{Duration, Instant},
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
    Get(
        std::path::PathBuf,
        Option<Account>,
        Option<std::path::PathBuf>,
    ),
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
    /// Close, and let the other version of Sparrow take over.
    HandOver,
}

/// Themes come from anyone, so they can only open pages on these sites.
const LINKS: [&str; 13] = [
    "www.facebook.com",
    "www.reddit.com",
    "modrinth.com",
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
fn also(plugin: &Value, words: &Words) -> Value {
    let Value::Map(all) = plugin else {
        return plugin.clone();
    };
    let mut all = (**all).clone();
    let said = |name: &str| words.say(&plugin.field(name).text());
    let find = format!(
        "{} {} {}",
        plugin.field("find").text(),
        said("name"),
        said("note")
    );
    all.insert("find".into(), find.as_str().into());
    Value::Map(all.into())
}
/// 2026-12-17 as December 17, 2026.
pub fn long_date(date: &str) -> String {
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

/// The original game is being prepared, to start with this build.
struct Getting {
    build: u64,
    /// The id of the account it is for.
    who: Option<String>,
    way: Way,
    percent: u8,
    /// Files came from Mojang, and from Azul and GitHub.
    online: [bool; 2],
    /// The player doesn't want to play after all. The check goes on, since it can renew the
    /// sign-in, and serves the next start.
    stopped: bool,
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
    left: Left,
}

/// What the button of a message does.
#[derive(Debug)]
pub enum After {
    Undo(Taken),
    Show(std::path::PathBuf),
}
/// A message that goes away by itself.
struct Passing {
    text: String,
    until: Instant,
    after: Option<After>,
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
    /// The language it speaks: its code and its words.
    words: (String, Option<Rc<Words>>),
    /// The profile's choice that `theme` comes from.
    wanted: String,
    pub notice: String,
    /// The player switched something, or went into the game, since the last sound.
    sounding: (bool, bool),
    /// Set for good news. Everything else stays until the player closes it.
    passing: Option<Passing>,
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
    /// The start that launch control shows, until the game closes the normal way.
    pub control: Option<Control>,
    /// The world or server that a game was started for.
    playing: String,
    pub home: Home,
    pub talks: Talks,
    pub updates: Updates,
    /// The id and face of everyone signed in, where it is known.
    faces: BTreeMap<String, (String, Rc<Picture>)>,
    flight: Option<Flight>,
    /// Who flies there instead of the bird, by id.
    pet: Option<&'static str>,
    /// The start screen while it shows: since when, how far a press moved it on, and
    /// its picture as themes know it.
    start: Option<(Option<Instant>, f64, Value)>,
    /// The latest picture of the flight, and what themes know about it.
    sky: Option<(String, Rc<Picture>, Value)>,
    /// The window's size when the flight was drawn.
    flew: [u32; 2],
    /// The same view in each look that the first setup offers.
    pub(crate) looks: Vec<(String, Rc<Picture>)>,
    /// The land of each version, where there is more than one.
    lands: Vec<(String, Rc<Picture>)>,
    /// Captures choose an hour.
    pub hour: Option<f64>,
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
    /// What a shortcut asked for. The window does it once it is there.
    pub first: Option<Command>,
    /// What the editor last put in the theme's file.
    wrote: Option<String>,
}

/// What others shouldn't see in a log.
fn secrets(library: &Library) -> Vec<&str> {
    let all = library.accounts.iter();
    all.flat_map(|a| [a.session(), a.id(), a.name()]).collect()
}
/// How much of the start screen's bar is full after `time` seconds, and how long that has
/// been so. The launcher opens often, so there it goes faster than in the game.
fn started(time: f64, early: f64) -> (f64, f64) {
    let end = (time - 0.85) * 1.4;
    let load = ((time - 0.5) / 0.35).clamp(0., 1.);
    (load, if end > 0. { end + early } else { 0. })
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
            words: Default::default(),
            wanted: String::new(),
            notice,
            sounding: (false, false),
            passing: None,
            listening: None,
            adding: None,
            making: None,
            design: None,
            log: None,
            bring: Bring::default(),
            running: None,
            getting: None,
            control: None,
            playing: String::new(),
            home: Home::default(),
            talks: Talks::open(root),
            updates: Updates::new(),
            faces: BTreeMap::new(),
            flight: None,
            pet: None,
            start: None,
            sky: None,
            flew: [0; 2],
            looks: Vec::new(),
            lands: Vec::new(),
            hour: None,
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
            first: None,
            wrote: None,
        };
        desk.wanted = desk.library.look.theme.clone();
        desk.show(&id)?;
        desk.find_faces();
        desk.look_back();
        desk.refresh();
        Ok(desk)
    }

    /// Change to a profile by its name.
    pub fn use_profile(&mut self, name: &str) -> Result<()> {
        let id = self.library.profile_named(name);
        let id = id.ok_or(format!("There is no profile called {name}."))?;
        if id != self.library.profile().0 {
            self.library.apply("profile_use", &[(id as f64).into()])?;
            self.follow()?;
        }
        Ok(())
    }
    /// Play as soon as the window is there. `way` is whether it is a world, and
    /// its folder or the server's address.
    pub fn play_first(&mut self, way: Option<(bool, String)>) {
        let (name, args) = match way {
            None => ("play", None),
            Some((true, world)) => ("world_play", Some(world.as_str().into())),
            Some((false, address)) => {
                let list = &self.library.saved.servers;
                let known = list
                    .iter()
                    .find(|s| s.address == address || s.name == address);
                let Some(server) = known else {
                    self.notice = format!("{address} isn't in your list of servers any more.");
                    self.refresh();
                    return;
                };
                ("join", Some((server.id as f64).into()))
            }
        };
        self.first = Some(Command {
            name: name.into(),
            args: args.into_iter().collect(),
        });
    }
    /// Put something on the desktop that starts right away.
    fn shortcut(&mut self, kind: &str, id: &Value) -> Result<()> {
        let number = id.num().unwrap_or(0.) as u64;
        let (name, mut args) = match kind {
            "profile" => {
                let name = self.library.profile_name(number);
                let name = name.ok_or("That profile was removed.")?.to_string();
                let args = vec!["--launch".into(), "--profile".into(), name.clone()];
                (format!("Sparrow {name}"), args)
            }
            "server" => {
                let server = self
                    .library
                    .server(number)
                    .ok_or("That server was removed.")?;
                let args = vec!["--server".into(), server.address.clone()];
                (server.name.clone(), args)
            }
            _ => return Err(format!("There are no shortcuts to a {kind}.")),
        };
        if crate::data_folder()
            .is_ok_and(|usual| usual.canonicalize().ok() != self.library.root.canonicalize().ok())
        {
            args.extend(["--data".into(), self.library.root.display().to_string()]);
        }
        let program = crate::installed::program()?;
        let file = shortcut::make(&shortcut::desktop()?, &name, &program, &args)?;
        let file = file.file_stem().unwrap_or_default().to_string_lossy();
        self.say(format!("{file} is on your desktop."), None);
        Ok(())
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
        self.show_pictures();
        self.refresh();
        Ok(())
    }
    pub fn shows_flight(&self) -> bool {
        self.ui.theme().uses("flight")
    }
    /// Show the start screen with the next picture, if the theme has a place for it.
    pub fn begin(&mut self) {
        self.start = (self.shows_flight() && self.ui.theme().uses("opening")).then(|| {
            (
                None,
                0.,
                Value::map([("on", false.into()), ("open", 0f64.into())]),
            )
        });
        self.refresh();
    }
    pub fn starts(&self) -> bool {
        self.start.is_some()
    }
    /// Go on to the end of the start screen.
    pub fn hurry(&mut self) {
        if let Some((Some(since), early, _)) = &mut self.start {
            let end = started(since.elapsed().as_secs_f64(), *early).1;
            *early += (flight::OPENS - end).max(0.);
        }
    }
    /// The start screen as it is now, or nothing once it is over.
    fn starting(&mut self, clock: f64, to: [f64; 2]) -> Option<Start> {
        let (since, early, _) = self.start.as_mut()?;
        let time = since
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64();
        let (load, end) = started(time, *early);
        let still = self.library.saved.calm;
        if end > if still { 1.4 } else { flight::OVER } {
            self.start = None;
            self.refresh();
            return None;
        }
        Some(Start {
            time,
            clock,
            load,
            end,
            to,
            joins: true,
            still,
        })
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
        let pet = self.library.pet();
        if self.pet != pet.map(|p| &*p.id) {
            self.pet = pet.map(|p| &*p.id);
            flight::fly_with(pet.map(|p| p.flight()).as_deref());
        }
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
                (self.running.is_some() || self.preparing().is_some()).into(),
            ),
            (
                "download",
                Value::map([
                    ("on", self.preparing().is_some().into()),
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
            ("playing", self.playing.as_str().into()),
            ("places", self.home.places()),
            ("shots", self.home.shots()),
            ("connections", self.talks.data()),
            (
                "update",
                self.updates
                    .data(self.library.saved.tests, &self.library.saved.skip),
            ),
            (
                "flight",
                self.sky.as_ref().map(|s| s.2.clone()).unwrap_or_default(),
            ),
            (
                "opening",
                match &self.start {
                    Some((.., shown)) => shown.clone(),
                    None => Value::map([("on", false.into()), ("open", 1f64.into())]),
                },
            ),
            ("account", self.who()),
            ("accounts", self.accounts()),
            ("notice", notice.as_str().into()),
            ("notice_log", log.into()),
            (
                "notice_act",
                match self.passing().and_then(|p| p.after.as_ref()) {
                    Some(After::Undo(_)) => "Undo",
                    Some(After::Show(_)) => "Show it",
                    None => "",
                }
                .into(),
            ),
            ("crash", self.crash_data()),
            ("launch", self.control_data()),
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
        let code = &self.library.saved.language;
        if self.words.0 != *code {
            self.words = (code.clone(), Words::of(code));
        }
        self.ui.words = self.words.1.clone();
        if let Some(words) = &self.ui.words
            && let Some(all) = data.get_mut("plugins")
        {
            // Their names in the player's language are found too.
            *all = all.list().iter().map(|p| also(p, words)).collect();
        }
        self.ui.set_data(data);
    }

    /// Tell the player that something worked, and maybe offer what comes next.
    pub fn say(&mut self, text: impl Into<String>, after: Option<After>) {
        let text = text.into();
        let read = Duration::from_millis(4000 + 60 * text.chars().count() as u64);
        self.log = None;
        self.notice.clone_from(&text);
        self.passing = Some(Passing {
            text,
            until: Instant::now() + read,
            after,
        });
    }
    /// Tell the player what went wrong. It stays until they close it.
    pub fn fail(&mut self, text: String) {
        self.log = None;
        self.passing = None;
        self.notice = text;
    }
    fn passing(&self) -> Option<&Passing> {
        self.passing.as_ref().filter(|p| p.text == self.notice)
    }
    /// When the message goes away by itself.
    pub fn fades(&self) -> Option<Instant> {
        self.passing().map(|p| p.until)
    }
    /// Take the message away once it is time.
    pub fn fade(&mut self, now: Instant) {
        if self.fades().is_some_and(|t| t <= now) {
            self.passing = None;
            self.notice.clear();
            self.refresh();
        }
    }

    /// Tell the player what went out. A problem with that shouldn't stop anything.
    pub fn talk(&mut self, who: &str, why: &str) {
        if let Err(e) = self.talks.note(who, why) {
            self.notice = e;
        }
    }
    /// A game started, maybe for a server or a world.
    fn joined(&mut self, way: &Way) {
        let server = way.server.and_then(|id| self.library.server(id));
        if let Some(name) = server.map(|s| s.name.clone()) {
            self.talk(&name, "You joined it");
            self.playing = name;
        } else {
            let world = way.world.as_deref().and_then(|w| self.home.world(w));
            self.playing = world.unwrap_or_default().into();
        }
    }
    /// Ask for the list of versions.
    pub fn look_for_updates(&mut self) -> Result<Ask> {
        let job = self.updates.look()?;
        let host = self.updates.host();
        self.talk(&host, "To look for a new version of Sparrow");
        Ok(Ask::Do(Work::Update(job)))
    }
    /// Look for worlds, servers and pictures again.
    pub fn look_home(&self) -> Ask {
        Ask::Do(Work::Home {
            play: self.library.play_folder(),
            servers: self.library.saved.servers.clone(),
        })
    }
    /// Read the faces of the accounts again.
    pub fn find_faces(&mut self) {
        self.shots += 1;
        let live = kestrel_interface::gpu::LIVE;
        let all = self.library.accounts.iter().filter_map(|a| {
            let skin = fs::read(kestrel_account::face(&self.library.root, a.id())).ok()?;
            let name = format!("{live}face{} {}", a.id(), self.shots);
            Some((a.id().to_string(), (name, Rc::new(home::face(&skin)?))))
        });
        self.faces = all.collect();
        self.show_pictures();
    }
    fn face(&self, id: &str) -> Value {
        self.faces.get(id).map_or("", |f| &f.0).into()
    }
    fn who(&self) -> Value {
        let mut who = self.library.who(self.signing.is_some());
        if let (Value::Map(map), Some(a)) = (&mut who, self.library.account()) {
            Rc::make_mut(map).insert("face".into(), self.face(a.id()));
        }
        who
    }
    fn accounts(&self) -> Value {
        let used = self.library.account().map(Account::id);
        let one = |a: &Account| {
            Value::map([
                ("id", a.id().into()),
                ("name", a.name().into()),
                ("here", (used == Some(a.id())).into()),
                ("face", self.face(a.id())),
            ])
        };
        self.library.accounts.iter().map(one).collect()
    }
    /// Offer every picture that isn't part of the theme.
    pub fn show_pictures(&mut self) {
        let sky = self.sky.iter().map(|(name, picture, _)| (name, picture));
        let faces = self.faces.values().map(|(name, picture)| (name, picture));
        let home = self
            .home
            .pictures()
            .iter()
            .map(|(name, picture)| (name, picture));
        let files = self
            .bring
            .files
            .pictures()
            .map(|(name, picture)| (name, picture));
        let looks = self.looks.iter().map(|(name, picture)| (name, picture));
        let shop = self.bring.shop.pictures().map(|(name, p)| (name, p));
        let files = files.chain(shop);
        let lands = self.lands.iter().map(|(name, picture)| (name, picture));
        let looks = looks.chain(lands);
        for (name, picture) in sky.chain(faces).chain(home).chain(files).chain(looks) {
            self.ui.set_picture(name, picture.clone());
        }
        if let Some((.., sky)) = &self.sky {
            self.ui.set_datum("flight", sky.clone());
        }
    }
    /// Whether the picture of the flight is for another size or another version. With less
    /// motion it would otherwise stay for a while.
    pub fn flew_past(&self, size: [u32; 2]) -> bool {
        let newer = self.library.client() == "newer";
        self.flew != size || self.flight.as_ref().is_some_and(|f| f.cherry != newer)
    }
    /// Draw the flight as it is now, for a window of this size.
    pub fn fly(&mut self, size: [u32; 2], dpi: f32) {
        self.flew = size;
        let pixel = ((size[0] as f32 / 420.).round() as u32).max(2);
        let cells = size.map(|n| n.div_ceil(pixel).max(1));
        if self.flight.as_ref().is_none_or(|f| f.size() != cells) {
            self.flight = Some(Flight::new(cells));
        }
        let small = (size[0] as f32 / dpi) < 900.;
        let mut now = Moment::now();
        now.hour = self.hour.unwrap_or(now.hour);
        let (bird, sun) = if small { (0.3, 0.36) } else { (0.34, 0.52) };
        let calm = self.library.saved.calm;
        let mut bird = [bird, 0.4];
        let start = self.starting(now.clock(), bird);
        if let Some(start) = &start {
            let at = start.bird(cells);
            bird = [0, 1].map(|i| at[i] / f64::from(cells[i]));
        }
        let builds = &self.library.saved.builds;
        if self.lands.is_empty() && builds.iter().any(|b| b.newer()) {
            let live = kestrel_interface::gpu::LIVE;
            let all = flight::lands().into_iter().enumerate();
            self.lands = all
                .map(|(i, p)| (format!("{live}land{i} 0"), Rc::new(p)))
                .collect();
            for (name, picture) in &self.lands {
                self.ui.set_picture(name, picture.clone());
            }
        }
        let Some(flight) = &mut self.flight else {
            return;
        };
        flight.cherry = self.library.client() == "newer";
        let picture = Rc::new(flight.draw(now, bird, sun, calm));
        self.shots += 1;
        let name = format!("{}flight {}", kestrel_interface::gpu::LIVE, self.shots);
        let long = |n: u32| Value::from(f64::from((n * pixel) as f32 / dpi));
        let sky = Value::map([
            ("picture", name.as_str().into()),
            ("w", long(cells[0])),
            ("h", long(cells[1])),
            ("hour", now.hour.into()),
            (
                "lands",
                self.lands.iter().map(|l| l.0.as_str().into()).collect(),
            ),
        ]);
        self.ui.set_picture(&name, picture.clone());
        self.ui.set_datum("flight", sky.clone());
        if let (Some(start), Some(shown)) = (start, &mut self.start) {
            let name = format!("{}start {}", kestrel_interface::gpu::LIVE, self.shots);
            shown.2 = Value::map([
                ("on", true.into()),
                ("picture", name.as_str().into()),
                ("w", long(cells[0])),
                ("h", long(cells[1])),
                ("open", start.open().into()),
            ]);
            let picture = flight::start(cells, start);
            self.ui.set_picture(&name, Rc::new(picture));
            self.ui.set_datum("opening", shown.2.clone());
        }
        self.sky = Some((name, picture, sky));
        if self.library.saved.setup && self.looks.is_empty() {
            let all = flight::looks().into_iter().enumerate();
            let live = kestrel_interface::gpu::LIVE;
            self.looks = all
                .map(|(i, p)| (format!("{live}look{i} 0"), Rc::new(p)))
                .collect();
            self.show_pictures();
            self.refresh();
        }
    }
    /// The flight as a PNG, for the browser. Without one its page is plain.
    pub fn scene(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        if let Some((_, picture, _)) = &self.sky {
            let mut png = png::Encoder::new(&mut bytes, picture.width, picture.height);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            let done = png.write_header();
            let done = done.and_then(|mut w| w.write_image_data(&picture.rgba));
            if done.is_err() {
                return Vec::new();
            }
        }
        bytes
    }
    /// How much larger everything is than usual. A theme always gets the least size it asks
    /// for, so in a small window it is less than what the player chose.
    pub fn larger(&self, size: [u32; 2], dpi: f32) -> f32 {
        let least = self.window.least.map(|n| n as f32);
        let fits = [0, 1].map(|i| size[i] as f32 / (least[i] * dpi).max(1.));
        let wanted = self.library.saved.larger as f32 / 100.;
        wanted.min(fits[0]).min(fits[1]).max(1.)
    }
    /// Whether the flight is on screen.
    pub fn flies(&self) -> bool {
        self.sky.as_ref().is_some_and(|s| self.ui.draws(&s.0))
    }

    /// Keep a new picture of the desktop, whose corner is at `at`.
    pub fn set_desktop(&mut self, at: [i32; 2], picture: Picture) {
        self.shots += 1;
        let name = format!("{}desktop {}", kestrel_interface::gpu::LIVE, self.shots);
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
        match done {
            Ok(name) if self.running.is_some() => {
                self.say(format!("{name} is on. The open game shows it too."), None);
            }
            Ok(name) => self.say(format!("{name} is on."), None),
            Err(e) => self.fail(format!("{file} can't be added. {e}")),
        }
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
        let had = old.as_ref().filter(|o| about::grew(new, o));
        let had = had.map(|o| (&o.reads[..], &o.changes[..]));
        let mut asks = about::asks(&new.reads, &new.changes, had);
        if old.is_none() {
            let brings = new.brings();
            asks.extend((!brings.is_empty()).then_some(("bring", "What it brings", brings)));
            let key = self.library.new_key(new);
            asks.extend(key.map(|k| ("key", "Its key", k)));
        }
        Value::map([
            ("problem", "".into()),
            ("file", file.as_str().into()),
            ("name", new.name.as_str().into()),
            ("note", new.note.as_str().into()),
            ("version", new.version.as_str().into()),
            ("author", new.author.as_str().into()),
            ("asks", sources::asked(&asks)),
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
                self.say(
                    "The settings are saved. An open game takes them over.",
                    None,
                );
            }
            "design_file" => asks.push(Ask::Show(self.designer()?.file().into())),
            _ => {}
        }
        Ok(())
    }
    /// A source or a plugin from one arrived, or didn't.
    pub fn fetched(&mut self, done: sources::Done) {
        self.log = None;
        match done {
            sources::Done::Lists(all) => self.notice = self.library.sources.listed(all),
            sources::Done::Plugin {
                source,
                offer,
                bytes,
            } => {
                self.library.sources.arrived(&source, &offer.id);
                let name = &offer.name;
                match bytes.and_then(|b| self.library.install(&source, &offer, &b)) {
                    Ok(say) => self.say(say, None),
                    Err(e) => self.fail(format!("{name} can't be added. {e}")),
                }
            }
        }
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
        match done {
            Ok(account) => {
                self.talk("Mojang", "Your name and skin");
                let hello = format!("You're signed in as {}.", account.name());
                match self.library.sign_in(account) {
                    Ok(()) => self.say(hello, None),
                    Err(e) => self.fail(e),
                }
            }
            Err(Problem::Cancelled) => self.notice.clear(),
            Err(e) => self.fail(e.to_string()),
        }
        self.refresh();
        true
    }

    /// The original game is being checked for a start that the player still wants.
    fn preparing(&self) -> Option<&Getting> {
        self.getting.as_ref().filter(|g| !g.stopped)
    }
    fn control_data(&self) -> Value {
        self.control.as_ref().map(Control::data).unwrap_or_default()
    }
    /// Whether launch control opens by itself: the player wants it and the theme has it.
    pub fn shows_launch(&self) -> bool {
        self.library.saved.launch && self.ui.theme().uses("launch")
    }
    /// Go to launch control, or away from it.
    fn turn(&mut self, there: bool) {
        if there && self.shows_launch() {
            self.ui.set_state("page", "launch".into());
        } else if !there && &*self.ui.state("page").text() == "launch" {
            self.ui.set_state("page", "home".into());
        }
    }
    /// The game wrote something. Returns whether it is open from now on.
    pub fn wrote(&mut self, lines: Vec<Line>) -> bool {
        let Some(control) = &mut self.control else {
            return false;
        };
        let open = control.wrote(lines);
        let data = self.control_data();
        self.ui.set_datum("launch", data);
        open
    }
    fn stop_launch(&mut self) {
        let Some(control) = &mut self.control else {
            return;
        };
        if let Some(g) = self.getting.as_mut().filter(|g| !g.stopped) {
            g.stopped = true;
        } else if self.running.is_some() {
            control.stop.0.store(true, Ordering::Relaxed);
        } else {
            return;
        }
        control.state = match control.state {
            State::Open => State::Forced,
            _ => State::Stopped,
        };
    }
    pub fn progress(&mut self, percent: u8, online: [bool; 2]) {
        if let Some(control) = self.control.as_mut().filter(|c| c.state == State::Starting) {
            control.reach(1);
        }
        if let Some(g) = &mut self.getting {
            g.percent = percent;
            let before = std::mem::replace(&mut g.online, online);
            if online[0] && !before[0] {
                self.talk("Mojang", "For the files of Minecraft");
            }
            if online[1] && !before[1] {
                self.talk("Azul and GitHub", "For Java on a Mac with Apple's chip");
            }
            self.refresh();
        }
    }
    /// The original game is ready, or could not be prepared. Returns whether it started.
    pub fn got(&mut self, checked: Checked, game: Result<Ready>) -> bool {
        let Some(g) = self.getting.take() else {
            return false;
        };
        if matches!(checked, Checked::Renewed(_) | Checked::Ended(_)) {
            self.talk("Microsoft", "To check that you are signed in");
        }
        let game = match checked {
            Checked::Renewed(account) => {
                self.talk("Mojang", "Your name and skin");
                self.notice = self.library.renewed(account).err().unwrap_or_default();
                game
            }
            Checked::Ended(e) => {
                let gone = self.library.sign_out(g.who.as_deref().unwrap_or_default());
                gone.and(Err(e))
            }
            _ if self.library.account().map(Account::id) != g.who.as_deref() => Err(
                "The account changed while Minecraft was getting ready. Press Play again.".into(),
            ),
            Checked::Failed(e) => Err(e),
            Checked::Offline => {
                self.notice =
                    "Microsoft can't be reached. Single player works, but servers may refuse you."
                        .into();
                game
            }
            Checked::Same => game,
        };
        if g.stopped {
            self.refresh();
            return false;
        }
        let started = game.and_then(|game| {
            let list = &self.library.saved.builds;
            let build = list.iter().find(|b| b.id == g.build);
            let build = build.cloned().ok_or("That build was removed.")?;
            let program = match &game {
                Ready::Old(game) if build.official => &game.java,
                _ => &build.program,
            };
            if self.library.saved.start.tell_windows(program) {
                self.library.save()?;
            }
            match game {
                Ready::Newer(game) if build.newer() => {
                    launch::start_newer(&self.library, &build, &game, &g.way)
                }
                Ready::Old(game) if build.port() => {
                    launch::start_port(&self.library, &build, &game, &g.way)
                }
                Ready::Old(game) if build.official => {
                    launch::start_official(&self.library, &build, &game, &g.way)
                }
                // Another version was chosen while the files of this one were on their way.
                _ => Err("The files of the other version are ready now. Press Play again.".into()),
            }
        });
        match started {
            Ok(run) => {
                if let Some(control) = &mut self.control {
                    control.note("Every file is as it should be");
                    control.started(&run.command, &run.memory);
                }
                self.running = Some(run);
                self.crash = None;
                self.joined(&g.way);
            }
            Err(e) => {
                self.notice = e;
                self.control = None;
                self.turn(false);
            }
        }
        self.refresh();
        self.running.is_some()
    }

    /// The game is over. Returns whether another theme shows, like `come_back`.
    pub fn finished(&mut self, code: Option<i32>) -> bool {
        let Some(run) = self.running.take() else {
            return false;
        };
        self.playing.clear();
        let how = code.map_or("unexpectedly".into(), |c| format!("with code {c}"));
        let say = format!("{} closed {how}.", run.name);
        // The game may have switched to another profile.
        let other = self.come_back();
        let state = self.control.as_ref().map(|c| c.state);
        if matches!(state, Some(State::Stopped | State::Forced)) {
            // That is neither a crash nor a sign that the plugins work.
            if run.official
                && let Err(e) = self.library.game_over(false)
            {
                self.notice = e;
            }
            self.turn(true);
            self.refresh();
            return other;
        }
        if run.official {
            self.over(code == Some(0), say, run.log);
        } else if code != Some(0) {
            self.notice = say;
            self.log = Some(run.log);
        }
        if self.crash.is_none() {
            self.control = None;
        }
        if let Some(control) = &mut self.control {
            control.state = State::Crashed;
        }
        self.turn(self.control.is_some());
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
            left: Left::find(&log, &self.library.play_folder(), last.started),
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
        let Some(crash) = self.crash.as_ref().filter(|_| self.preparing().is_none()) else {
            return Value::Null;
        };
        let name = self.library.profile_name(crash.profile);
        let reason = crash.left.reason();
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
            ("reason", reason.map_or("", |r| r.name).into()),
            ("advice", reason.map_or("", |r| r.advice).into()),
        ])
    }
    /// What helps others to find out why the game crashed.
    fn report(&self) -> Result<String> {
        let crash = self.crash.as_ref().ok_or("There is no crash to report.")?;
        let mut about = format!(
            "Sparrow {} on {} {}\nThe game ran for {} minutes",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            crash.minutes
        );
        if crash.safe {
            about += " without plugins";
        }
        about += &format!(
            ".\nPlugins: {}",
            self.library.on_in(crash.profile).join(", ")
        );
        if let Some(reason) = crash.left.reason() {
            about += &format!("\nProbably: {}", reason.name);
        }
        Ok(crash.left.report(&about, &secrets(&self.library)))
    }

    /// Edit the theme on screen. One that ships with Sparrow is copied first.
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
                // Only a HUD in the game has these.
                Out::Do(..) | Out::Back(_) | Out::Other => {}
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

    /// Carry out one thing that nobody pressed.
    pub fn does(&mut self, command: &Command) -> Vec<Ask> {
        let mut asks = Vec::new();
        if let Err(e) = self.act(command, &mut asks) {
            self.notice = e;
        }
        self.refresh();
        asks
    }

    /// The sound for what the player just did, if they want any.
    pub fn hear(&mut self) -> Option<String> {
        let (toggled, plays) = std::mem::take(&mut self.sounding);
        let mut open = self.ui.named("dialog").text().to_string();
        for name in ["pop", "naming", "dropped"] {
            open.push_str(&self.ui.state(name).text());
        }
        if self.ui.state("finding").truthy() {
            open.push_str("finding");
        }
        let sound = self.ui.hear(open, toggled);
        let sound = if plays { Some("arrive".into()) } else { sound };
        sound.filter(|_| self.library.saved.sounds)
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
            let switched = command.args.iter().any(|a| matches!(a, Value::Bool(_)));
            self.sounding.0 |= switched || &*command.name == "option_press";
            let plays = ["play", "play_safe", "play_with", "join", "world_play"];
            self.sounding.1 |= plays.contains(&&*command.name);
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
            "play_with" => {
                // For this game only.
                let old = self.library.client();
                let client = args[0].text().to_string();
                self.library
                    .apply("client_use", &[client.as_str().into()])?;
                let play = Command {
                    name: "play".into(),
                    args: Vec::new(),
                };
                let done = self.act(&play, asks);
                self.library.apply("client_use", &[old.into()])?;
                done?;
            }
            "play" | "play_safe" | "join" | "world_play" => {
                if self.preparing().is_some() {
                    return Err("Minecraft is still being prepared.".into());
                }
                if self.running.is_some() {
                    return Err("The game is already running.".into());
                }
                self.library.list_profiles()?;
                let first = args.first();
                let world = first.filter(|_| &**name == "world_play");
                let server = first.filter(|_| &**name == "join").and_then(Value::num);
                let way = Way {
                    server: server.map(|n| n as u64),
                    world: world.map(|w| w.text().to_string()),
                    safe: &**name == "play_safe",
                };
                let build = self.library.build();
                let official = build.is_some_and(|b| b.official);
                let signed = build.filter(|b| b.signed()).map(|b| b.id);
                let plugins = match way.safe {
                    true => 0,
                    false => self.library.active_plugins().len(),
                };
                let control = |library: &Library, build| {
                    let log = launch::log(library, build);
                    Control::new(library.profile().1, log, official.then_some(plugins))
                };
                if let Some(build) = signed {
                    launch::session(&self.library)?;
                    let mut control = control(&self.library, build);
                    control.note("Checking the sign-in and Minecraft's files");
                    self.control = Some(control);
                }
                if let Some(build) = signed
                    && let Some(g) = &mut self.getting
                {
                    // The check of a start that was stopped is still going.
                    (g.build, g.way, g.stopped) = (build, way, false);
                } else if let Some(build) = signed {
                    let account = self.library.account().cloned();
                    self.getting = Some(Getting {
                        build,
                        who: account.as_ref().map(|a| a.id().into()),
                        way,
                        percent: 0,
                        online: [false; 2],
                        stopped: false,
                    });
                    let list = &self.library.saved.builds;
                    let newer = list.iter().find(|b| b.id == build && b.newer());
                    // The program that prepares the files is beside the game.
                    let tools = newer.and_then(|b| b.program.parent()).map(Into::into);
                    asks.push(Ask::Get(self.library.game_folder(), account, tools));
                } else {
                    let run = launch::start(&self.library, &way)?;
                    let build = self.library.build().map_or(0, |b| b.id);
                    let mut control = control(&self.library, build);
                    control.started(&run.command, "");
                    self.control = Some(control);
                    self.running = Some(run);
                    self.crash = None;
                    self.joined(&way);
                    asks.push(Ask::Started);
                }
                self.notice.clear();
                self.log = None;
                self.ui.set_state("log_find", "".into());
                self.turn(true);
            }
            "update_look" => asks.push(self.look_for_updates()?),
            "update_get" => {
                let job = self.updates.get(self.library.saved.tests)?;
                asks.push(Ask::Do(Work::Update(job)));
            }
            "update_use" | "update_back" => {
                if self.running.is_some() || self.getting.is_some() {
                    return Err("Close Minecraft first, since it uses Sparrow's files.".into());
                }
                match &**name {
                    "update_use" => self.updates.use_it()?,
                    _ => self.updates.go_back()?,
                }
                asks.push(Ask::HandOver);
            }
            "update_skip" => {
                self.library.saved.skip = args[0].text().to_string();
                self.library.save()?;
            }
            "crash_clear" => {
                self.crash = None;
                self.control = self.control.take().filter(|c| c.state != State::Crashed);
                self.turn(self.control.is_some() && &*self.ui.state("page").text() == "launch");
            }
            "launch_stop" => self.stop_launch(),
            "launch_find" | "launch_show" | "launch_copy" => {
                let control = self.control.as_mut();
                let control = control.ok_or("There is no log of a start.")?;
                match &**name {
                    "launch_find" => control.find(&args[0].text()),
                    "launch_show" => control.show(&args[0].text()),
                    _ => {
                        asks.push(Ask::Copy(control.text(&secrets(&self.library))));
                        self.say("The log is copied.", None);
                    }
                }
            }
            "report_save" => {
                let bytes = self.report()?.into_bytes();
                asks.push(Ask::Save("kestrel-report.txt".into(), Arc::new(bytes)));
            }
            "report_share" => {
                self.talk("mclo.gs", "To share your crash report");
                asks.push(Ask::Do(Work::Report(self.report()?)));
            }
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
                self.talk("Microsoft", "To sign you in");
                asks.push(Ask::SignIn(stop));
            }
            "sign_cancel" => self.stop_signing(),
            "sign_out" => {
                self.stop_signing();
                let id = self.library.account().map(|a| a.id().to_string());
                self.library.sign_out(&id.unwrap_or_default())?;
            }
            "account_use" => self.library.use_account(&args[0].text())?,
            "account_remove" => self.library.sign_out(&args[0].text())?,
            "shortcut" => self.shortcut(&args[0].text(), &args[1])?,
            "shot_show" => {
                let shot = self.home.shot(args[0].num().unwrap_or(-1.) as usize);
                asks.extend(shot.map(|s| Ask::Show(s.path.clone())));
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
                    "{} is in use now. Edit it here, or change {} yourself.",
                    themes::name(&id),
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
                    return Err("This theme's link goes to a site Sparrow doesn't open.".into());
                }
                asks.push(Ask::Link(link));
            }
            "log_open" => {
                let crash = self.crash.as_ref().map(|c| c.log.clone());
                let start = self.control.as_ref().map(|c| c.log.clone());
                asks.extend(self.log.clone().or(crash).or(start).map(Ask::Open));
            }
            "notice_act" => match self.passing.take().and_then(|p| p.after) {
                Some(After::Undo(taken)) => {
                    self.notice.clear();
                    self.library.put_back(taken)?;
                    asks.push(self.look_home());
                }
                Some(After::Show(path)) => {
                    self.notice.clear();
                    asks.push(Ask::Show(path));
                }
                None => {}
            },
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
                let taken = self.library.taken(name, args);
                let done = self.library.apply(name, args);
                if done.is_ok() {
                    if let Some((what, taken)) = taken {
                        self.say(format!("{what} is removed."), Some(After::Undo(taken)));
                    }
                    match &**name {
                        "server_add" | "server_remove" => asks.push(self.look_home()),
                        "rule_set" => self.say("The rule is saved.", None),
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
