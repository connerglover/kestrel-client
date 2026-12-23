//! What the launcher does with files from elsewhere: the first setup, imports from
//! other launchers, the Files page, and profiles and themes that people share.
use crate::{
    desk::{Ask, Desk, Stop},
    files::{Done, Files, KINDS, Work, names, size},
    library::Result,
    themes,
};
use kestrel_interface::Value;
use kestrel_store::{
    import::{Found, LAUNCHERS, Place, Step, Wanted},
    own::Part,
    share::{self, Shared},
};
use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
};

/// Something with a tick box.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tick {
    id: &'static str,
    name: String,
    note: String,
    on: bool,
}
fn tick(id: &'static str, name: &str, note: String, on: bool) -> Tick {
    Tick {
        id,
        name: name.into(),
        note,
        on,
    }
}
fn ticks(all: &[Tick]) -> Value {
    let one = |t: &Tick| {
        Value::map([
            ("id", t.id.into()),
            ("name", t.name.as_str().into()),
            ("note", t.note.as_str().into()),
            ("on", t.on.into()),
        ])
    };
    all.iter().map(one).collect()
}
fn on(all: &[Tick], id: &str) -> bool {
    all.iter().any(|t| t.id == id && t.on)
}

/// Where an import is.
#[derive(Default)]
enum Import {
    #[default]
    Start,
    Looking,
    Choose(Vec<Place>),
    /// Nothing there. Says why.
    Nothing(&'static str),
    Found(Arc<Found>, Vec<Tick>),
    Copying(Stop, Step, Vec<Tick>),
    /// It is over. Says how it went.
    Over(String),
}
/// What a computer can do.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub gpu: String,
    /// It has a graphics card of its own.
    pub strong: bool,
    pub size: [u32; 2],
    pub hz: u32,
    pub cores: usize,
}
impl Machine {
    fn chunks(&self) -> u32 {
        match (self.strong, self.cores) {
            (true, 8..) => 16,
            (true, _) => 12,
            _ => 8,
        }
    }
    /// The frame rate limit, where 260 is none, and whether to wait for the display.
    fn frames(&self) -> (u32, bool) {
        if self.strong {
            (((self.hz / 10 + 1) * 10).clamp(60, 260), false)
        } else {
            ((self.hz.div_ceil(10) * 10).clamp(30, 260), true)
        }
    }
    fn lines(&self) -> Vec<(String, String)> {
        let (frames, wait) = self.frames();
        [
            ("renderDistance", self.chunks().to_string()),
            ("maxFps", frames.to_string()),
            ("enableVsync", wait.to_string()),
        ]
        .map(|(k, v)| (k.into(), v))
        .into()
    }
    fn data(&self) -> Value {
        let (frames, wait) = self.frames();
        let [w, h] = self.size;
        let at = if self.hz > 0 {
            format!(" at {} Hz", self.hz)
        } else {
            String::new()
        };
        let kind = if self.strong {
            "Its own graphics card"
        } else {
            "Graphics built into the processor"
        };
        let limit = match frames {
            260 => "No limit".to_string(),
            n => format!("{n} FPS"),
        };
        let why = if wait {
            "The same as your display, which saves power"
        } else {
            "Just above your display, for the least delay"
        };
        Value::map([
            (
                "name",
                format!("{}, {w} x {h}{at}", self.gpu).as_str().into(),
            ),
            (
                "note",
                format!("{kind}, {} processor cores", self.cores)
                    .as_str()
                    .into(),
            ),
            ("strong", self.strong.into()),
            ("chunks", f64::from(self.chunks()).into()),
            ("frames", limit.as_str().into()),
            ("frames_note", why.into()),
        ])
    }
}

#[derive(Default)]
pub struct Bring {
    pub files: Files,
    import: Import,
    /// The launcher that the player picked, by name.
    from: String,
    /// The player went on with something else while files are copied.
    away: bool,
    /// The last import put settings in the profile.
    settings: bool,
    share: Option<(u64, Vec<Tick>)>,
    shared: Option<Result<(Shared, Vec<Tick>)>>,
    pub machine: Option<Machine>,
}

impl Bring {
    fn launcher(&self) -> &str {
        if self.from.is_empty() {
            "that folder"
        } else {
            &self.from
        }
    }
    /// `profile` gets the settings. It is nothing for one that is brand new.
    fn import_data(&self, profile: Option<&str>) -> Value {
        let (mut state, mut note) = ("", String::new());
        let (mut places, mut parts) = (Value::from_iter([]), Value::from_iter([]));
        let (mut title, mut name, mut at) = (String::new(), String::new(), 0.);
        match &self.import {
            Import::Start => {}
            Import::Looking => state = "looking",
            Import::Over(say) => {
                state = "over";
                note.clone_from(say);
            }
            Import::Choose(all) => {
                state = "choose";
                let one = |(i, p): (usize, &Place)| {
                    let note = if p.version.is_empty() {
                        String::new()
                    } else {
                        format!("Minecraft {}", p.version)
                    };
                    Value::map([
                        ("id", (i as f64).into()),
                        ("name", p.name.as_str().into()),
                        ("note", note.as_str().into()),
                    ])
                };
                places = all.iter().enumerate().map(one).collect();
            }
            Import::Nothing(why) => {
                state = "nothing";
                note = match *why {
                    "" => {
                        "There are no settings, worlds or packs there that Kestrel can use.".into()
                    }
                    "folder" => {
                        "That folder isn't one a launcher or a game keeps its files in.".into()
                    }
                    _ => format!(
                        "{} isn't in its usual folder. Choose the folder yourself, or pick another launcher.",
                        self.launcher()
                    ),
                };
            }
            Import::Found(found, all) => {
                state = "found";
                parts = ticks(all);
                let count = |n: usize, one: &str, many: &str| match n {
                    0 => None,
                    1 => Some(one.to_string()),
                    n => Some(format!("{n} {many}")),
                };
                let newer = "world that a newer Minecraft made";
                let others = "resource pack for another version";
                let left = [
                    count(
                        found.newer_worlds,
                        &format!("a {newer}"),
                        "worlds that a newer Minecraft made",
                    ),
                    count(
                        found.other_packs,
                        &format!("a {others}"),
                        "resource packs for other versions",
                    ),
                ];
                let left: Vec<_> = left.into_iter().flatten().collect();
                let left: String = left.iter().map(|l| format!("{l}, ")).collect();
                note = format!(
                    "Left out: {left}accounts, mods and anything Kestrel doesn't know. A world with a name you already have is added as a second one."
                );
                if let Some(name) = profile
                    && (found.has_settings() || found.has_keys())
                {
                    note = format!(
                        "Settings and keys go to the {name} profile, which is backed up first. {note}"
                    );
                }
            }
            Import::Copying(stop, step, _) => {
                state = "copying";
                let kind = match step.kind {
                    "worlds" => "worlds",
                    "packs" => "resource packs",
                    _ => "screenshots",
                };
                title = if stop.0.load(Ordering::Relaxed) {
                    "Stopping".into()
                } else if step.count == 0 {
                    "Copying".into()
                } else {
                    format!("Copying {} of {} {kind}", step.index, step.count)
                };
                if step.count > 0 {
                    name = format!("{}, {}", step.name, size(step.size));
                }
                at = step.done as f64 / step.total.max(1) as f64;
            }
        }
        Value::map([
            ("state", state.into()),
            ("from", self.launcher().into()),
            ("note", note.as_str().into()),
            ("places", places),
            ("parts", parts),
            ("title", title.as_str().into()),
            ("name", name.as_str().into()),
            ("at", at.into()),
        ])
    }
}

fn found_ticks(found: &Found) -> Vec<Tick> {
    let mut all = Vec::new();
    if found.has_settings() {
        let note = format!("FOV {}, {} chunks, sound and chat", found.fov, found.chunks);
        all.push(tick("settings", "Settings", note, true));
    }
    if found.has_keys() {
        let note = match found.other_keys {
            0 => "The same as Minecraft's defaults".into(),
            1 => "1 differs from Minecraft's defaults".into(),
            n => format!("{n} differ from Minecraft's defaults"),
        };
        all.push(tick("keys", "Keys", note, true));
    }
    let kinds = [
        ("worlds", &found.worlds, "world", true),
        ("packs", &found.packs, "resource pack", true),
        ("shots", &found.shots, "screenshot", false),
    ];
    for (id, items, one, on) in kinds {
        if items.is_empty() {
            continue;
        }
        let s = if items.len() == 1 { "" } else { "s" };
        let bytes = size(items.iter().map(|i| i.bytes).sum());
        let called: Vec<_> = items.iter().map(|i| &*i.name).collect();
        let note = if id == "shots" {
            bytes
        } else {
            format!("{}, {bytes}", names(&called))
        };
        all.push(tick(id, &format!("{} {one}{s}", items.len()), note, on));
    }
    all
}

impl Desk {
    /// Data for themes that comes from here.
    pub fn bring_data(&self) -> Vec<(&'static str, Value)> {
        let b = &self.bring;
        let two = |(id, name): &(&str, &str)| {
            let note = if *id == "minecraft" {
                "The usual .minecraft folder"
            } else {
                "Settings, worlds and packs"
            };
            Value::map([
                ("id", (*id).into()),
                ("name", (*name).into()),
                ("note", note.into()),
            ])
        };
        let share = b.share.as_ref().map(|(id, all)| {
            let name = self.library.profile_name(*id).unwrap_or_default();
            Value::map([("name", name.into()), ("parts", ticks(all))])
        });
        let shared = b.shared.as_ref().map(|shared| match shared {
            Err(e) => Value::map([("problem", e.as_str().into())]),
            Ok((shared, all)) => {
                let missing = self.library.missing(shared);
                let called: Vec<_> = missing.iter().map(String::as_str).collect();
                Value::map([
                    ("problem", "".into()),
                    ("name", shared.name.as_str().into()),
                    ("profile", shared.whole.into()),
                    ("size", size(shared.theme_bytes()).as_str().into()),
                    ("parts", ticks(all)),
                    ("missing", (missing.len() as f64).into()),
                    ("missing_names", names(&called).as_str().into()),
                ])
            }
        });
        let profile = (!self.library.saved.setup).then(|| self.library.profile().1);
        let setup = Value::map([
            ("on", self.library.saved.setup.into()),
            ("look", self.library.style().into()),
            ("imported", b.settings.into()),
            (
                "machine",
                b.machine.as_ref().map(Machine::data).unwrap_or_default(),
            ),
        ]);
        vec![
            ("launchers", LAUNCHERS.iter().map(two).collect()),
            ("import", b.import_data(profile)),
            ("files", b.files.data()),
            ("file_kinds", KINDS.iter().map(two).collect()),
            ("share", share.unwrap_or_default()),
            ("shared", shared.unwrap_or_default()),
            ("setup", setup),
            ("controls", self.library.controls()),
        ]
    }

    fn list_files(&self, asks: &mut Vec<Ask>) {
        if !self.bring.files.kind.is_empty() {
            let listing = self.library.listing(&self.bring.files.kind);
            asks.push(Ask::Do(Work::List(listing)));
        }
    }
    /// The player is back, and may have changed files meanwhile.
    pub fn list_again(&mut self) -> Vec<Ask> {
        let mut asks = Vec::new();
        self.list_files(&mut asks);
        asks
    }

    /// Carry out an action of a theme. Returns false for those of others.
    pub fn bring(&mut self, name: &str, args: &[Value], asks: &mut Vec<Ask>) -> Result<bool> {
        let text = |i: usize| args[i].text().to_string();
        match name {
            "files_show" => {
                self.bring.files.show(&text(0))?;
                self.list_files(asks);
            }
            "files_find" => self.bring.files.find(&text(0)),
            "files_more" => self.bring.files.more(),
            "files_open" => {
                let folder = self.library.folder_of(&self.bring.files.kind);
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                asks.push(Ask::Open(folder));
            }
            "file_show" => {
                let row = self.bring.files.row(&text(0))?;
                asks.push(Ask::Show(row.path.clone()));
            }
            "file_delete" => {
                let row = self.bring.files.row(&text(0))?.clone();
                self.library.may_delete(&self.bring.files.kind, &row)?;
                asks.push(Ask::Do(Work::Recycle {
                    name: row.told(),
                    path: row.path,
                }));
            }
            "file_restore" => {
                let row = self.bring.files.row(&text(0))?;
                if !row.world {
                    return Err("Only backups of worlds come back this way.".into());
                }
                asks.push(Ask::Do(Work::Unpack {
                    zip: row.path.clone(),
                    saves: self.library.play_folder().join("saves"),
                }));
            }
            "import_from" => {
                let known = LAUNCHERS.iter().find(|l| l.0 == text(0));
                let (id, name) = known.ok_or("Kestrel doesn't know that launcher.")?;
                self.bring.from = (*name).into();
                self.bring.import = Import::Looking;
                asks.push(Ask::Do(Work::Find {
                    launcher: (*id).into(),
                    folder: None,
                }));
            }
            "import_folder" => asks.push(Ask::PickFolder),
            "import_place" => {
                let at = args[0].num().unwrap_or(-1.);
                if let Import::Choose(all) = &self.bring.import
                    && let Some(place) = all.get(at as usize).filter(|_| at >= 0.)
                {
                    asks.push(Ask::Do(Work::Look(place.clone())));
                    self.bring.import = Import::Looking;
                }
            }
            "import_copy" => self.begin_copy(asks)?,
            "import_clear" => {
                // Copying goes on until it is told to stop.
                if matches!(self.bring.import, Import::Copying(..)) {
                    self.bring.away = true;
                } else {
                    self.bring.import = Import::Start;
                }
            }
            "import_stop" => {
                if let Import::Copying(stop, ..) = &self.bring.import {
                    stop.0.store(true, Ordering::Relaxed);
                }
            }
            "tick" => {
                let list = match (&*text(0), &mut self.bring) {
                    ("import", b) => match &mut b.import {
                        Import::Found(_, all) => Some(all),
                        _ => None,
                    },
                    ("share", b) => b.share.as_mut().map(|s| &mut s.1),
                    ("shared", b) => match &mut b.shared {
                        Some(Ok((_, all))) => Some(all),
                        _ => None,
                    },
                    _ => None,
                };
                let id = text(1);
                if let Some(t) = list.and_then(|l| l.iter_mut().find(|t| t.id == id)) {
                    t.on = !t.on;
                }
            }
            "profile_share" => self.begin_share(args[0].num().unwrap_or(0.) as u64)?,
            "share_save" => self.save_share(asks)?,
            "share_clear" => self.bring.share = None,
            "theme_share" => {
                let id = text(0);
                let folder = themes::location(&self.library.root, &id)
                    .ok_or("Everyone already has the themes that come with Kestrel.")?;
                let files = share::theme_files(&folder).map_err(|e| e.to_string())?;
                let shared = Shared::of_theme(themes::name(&id), files);
                let bytes = share::write(&shared).map_err(|e| e.to_string())?;
                asks.push(Ask::Save(
                    format!("{}.{}", shared.name, share::THEME),
                    Arc::new(bytes),
                ));
            }
            "shared_add" => asks.push(Ask::PickShared),
            "shared_clear" => self.bring.shared = None,
            "shared_take" => {
                let Some(Ok((shared, all))) = self.bring.shared.take() else {
                    return Ok(true);
                };
                self.notice = self.library.take_shared(&shared, &|id| on(&all, id))?;
                self.log = None;
            }
            "setup_look" => self.library.set_style(&text(0))?,
            "setup_speed" => {
                if let Some(machine) = &self.bring.machine {
                    self.library.set_game(&machine.lines())?;
                }
            }
            "setup_done" => {
                self.library.saved.setup = false;
                self.library.save()?;
                self.notice = "You're set. Everything can be changed in Settings.".into();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn begin_copy(&mut self, asks: &mut Vec<Ask>) -> Result<()> {
        let Import::Found(found, all) = &self.bring.import else {
            return Ok(());
        };
        let (found, all) = (found.clone(), all.clone());
        let lines = found.lines(on(&all, "settings"), on(&all, "keys"));
        if !all.iter().any(|t| t.on) {
            return Err("Choose something to copy first.".into());
        }
        if !lines.is_empty() {
            self.library.bring_settings(&lines)?;
            self.bring.settings = on(&all, "settings");
        }
        let wanted = Wanted {
            worlds: on(&all, "worlds"),
            packs: on(&all, "packs"),
            shots: on(&all, "shots"),
        };
        let stop = Stop::default();
        self.bring.import = Import::Copying(stop.clone(), Step::default(), all);
        self.bring.away = false;
        self.notice.clear();
        asks.push(Ask::Do(Work::Copy {
            found,
            wanted,
            game: self.library.play_folder(),
            stop,
        }));
        Ok(())
    }
    fn begin_share(&mut self, id: u64) -> Result<()> {
        let (facts, theme, plugins) = self.library.sharing(id)?;
        let look = if facts.changed { ", changed" } else { "" };
        let hud = if facts.hud || facts.menu {
            "Arranged by you"
        } else {
            "Kestrel's own"
        };
        let count = match plugins {
            0 => "None on".into(),
            1 => "1 plugin, by name only".into(),
            n => format!("{n} plugins, by name only"),
        };
        let all = vec![
            tick(
                "game",
                "Game settings and keys",
                crate::library::plain_game(&facts),
                true,
            ),
            tick("look", "Look", format!("{}{look}", facts.look), true),
            tick("hud", "HUD and menus", hud.into(), true),
            tick("theme", "Theme", theme, true),
            tick("plugins", "Plugin choices", count, true),
        ];
        self.bring.share = Some((id, all));
        Ok(())
    }
    fn save_share(&mut self, asks: &mut Vec<Ask>) -> Result<()> {
        let Some((id, all)) = &self.bring.share else {
            return Ok(());
        };
        if !all.iter().any(|t| t.on) {
            return Err("Choose at least one part.".into());
        }
        let shared = self.library.share(*id, &|part| on(all, part))?;
        let bytes = share::write(&shared).map_err(|e| e.to_string())?;
        let name = shared
            .name
            .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "");
        asks.push(Ask::Save(
            format!("{name}.{}", share::PROFILE),
            Arc::new(bytes),
        ));
        self.bring.share = None;
        Ok(())
    }

    /// The player picked a folder to import from.
    pub fn picked_folder(&mut self, folder: &Path) -> Work {
        // Whatever launcher was looked for before, this is its folder.
        if !matches!(self.bring.import, Import::Nothing(_)) {
            self.bring.from.clear();
        }
        self.bring.import = Import::Looking;
        self.refresh();
        Work::Find {
            launcher: String::new(),
            folder: Some(folder.into()),
        }
    }
    /// Files were dropped on the window.
    pub fn dropped(&mut self, path: &Path) -> Work {
        let end = path.extension().unwrap_or_default().to_string_lossy();
        if [share::PROFILE, share::THEME].contains(&&*end.to_lowercase()) {
            return Work::Read(path.into());
        }
        Work::Take {
            path: path.into(),
            root: self.library.root.clone(),
            play: self.library.play_folder(),
        }
    }
    pub fn copying(&mut self, now: Step) {
        if let Import::Copying(_, step, _) = &mut self.bring.import {
            *step = now;
            self.refresh();
        }
    }
    /// Something that took a while is ready. Returns what to do next.
    pub fn worked(&mut self, done: Done) -> Vec<Ask> {
        let mut asks = Vec::new();
        match done {
            Done::Listed(kind, rows) => self.bring.files.listed(&kind, rows),
            Done::Said(said, kind) => {
                self.notice = said.unwrap_or_else(|e| e);
                self.log = None;
                self.library.look_around();
                if !kind.is_empty() && self.bring.files.kind != kind {
                    // Show it where it went, the next time the page opens.
                    let _ = self.bring.files.show(kind);
                }
                self.list_files(&mut asks);
            }
            Done::Places(launcher, places) => {
                if !matches!(self.bring.import, Import::Looking) {
                    return asks;
                }
                self.bring.import = match &places[..] {
                    [] if launcher.is_empty() => Import::Nothing("folder"),
                    [] => Import::Nothing("missing"),
                    [one] => {
                        asks.push(Ask::Do(Work::Look(one.clone())));
                        Import::Looking
                    }
                    _ => Import::Choose(places),
                };
            }
            Done::Looked(found) => {
                if !matches!(self.bring.import, Import::Looking) {
                    return asks;
                }
                self.bring.import = if found.empty() {
                    Import::Nothing("")
                } else {
                    let all = found_ticks(&found);
                    Import::Found(Arc::new(found), all)
                };
            }
            Done::Copied(done) => {
                let was = std::mem::take(&mut self.bring.import);
                let Import::Copying(_, _, all) = was else {
                    return asks;
                };
                let settings = on(&all, "settings") || on(&all, "keys");
                let say = match done {
                    Err(e) => format!("Copying stopped. {e}"),
                    Ok(done) => {
                        let mut say = match done.files {
                            0 if settings && !done.stopped => {
                                format!(
                                    "The settings are in the {} profile.",
                                    self.library.profile().1
                                )
                            }
                            0 => "No files were copied.".into(),
                            1 => "1 file was copied.".into(),
                            n => format!("{n} files were copied."),
                        };
                        if done.stopped {
                            say = format!("You stopped it. {say}");
                        }
                        let failed: Vec<_> = done.failed.iter().map(String::as_str).collect();
                        if !failed.is_empty() {
                            say += &format!(" {} could not be read.", names(&failed));
                        }
                        say + " The originals are untouched."
                    }
                };
                if self.bring.away {
                    self.notice = say;
                    self.log = None;
                } else {
                    self.bring.import = Import::Over(say);
                }
                self.library.look_around();
                self.list_files(&mut asks);
            }
            Done::Shared(shared) => {
                self.bring.shared = Some(shared.map(|shared| {
                    let all = self.shared_ticks(&shared);
                    (shared, all)
                }));
            }
        }
        self.refresh();
        asks
    }
    fn shared_ticks(&self, shared: &Shared) -> Vec<Tick> {
        let facts = shared.facts();
        let mut all = Vec::new();
        if !shared.whole {
            return all;
        }
        for part in shared.parts() {
            all.push(match part {
                Part::Game => tick(
                    "game",
                    "Game settings and keys",
                    crate::library::plain_game(&facts),
                    true,
                ),
                Part::Look => {
                    let pack = shared.pack();
                    let known = pack.is_empty()
                        || self
                            .library
                            .play_folder()
                            .join("shaders")
                            .join(&pack)
                            .is_dir();
                    let mut note = facts.look.clone();
                    if facts.changed {
                        note += ", changed";
                    }
                    if !known {
                        note = format!("Needs the shader pack {pack}, which you don't have");
                    }
                    tick("look", "Look", note, known)
                }
                Part::Hud => {
                    let own = facts.hud || facts.menu;
                    let note = if own { "Arranged" } else { "Kestrel's own" };
                    tick("hud", "HUD and menus", note.into(), true)
                }
            });
        }
        if let Some(theme) = &shared.theme {
            let note = if shared.theme_files.is_empty() {
                themes::name(theme).to_string()
            } else {
                format!("Its own, {}", size(shared.theme_bytes()))
            };
            all.push(tick("theme", "Theme", note, true));
        }
        if let Some((plugins, _)) = &shared.plugins {
            let note = match plugins.len() {
                0 => "None on".into(),
                1 => "1 plugin on".into(),
                n => format!("{n} plugins on"),
            };
            all.push(tick("plugins", "Plugin choices", note, true));
        }
        all
    }
}

#[test]
fn advice_fits_the_computer() {
    let machine = |strong, hz, cores| Machine {
        gpu: "Card".into(),
        strong,
        size: [2560, 1440],
        hz,
        cores,
    };
    assert_eq!(machine(true, 240, 12).frames(), (250, false));
    assert_eq!(machine(true, 144, 12).chunks(), 16);
    assert_eq!(machine(true, 144, 4).chunks(), 12);
    assert_eq!(machine(true, 360, 12).frames(), (260, false));
    assert_eq!(machine(false, 60, 8).frames(), (60, true));
    assert_eq!(machine(false, 60, 8).chunks(), 8);
}
