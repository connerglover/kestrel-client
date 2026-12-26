//! Work on files that can take a while, so it happens beside the window: the list
//! on the Files page, imports, world backups and the Recycle Bin.
use crate::{
    desk::Stop,
    home,
    library::{Result, Server, ago},
    themes,
};
use kestrel_interface::{
    Value,
    gpu::LIVE,
    theme::{Picture, decode_small},
};
use kestrel_store::{
    import::{self, Copied, Found, LAUNCHERS, Place, Step, Wanted},
    share::{self, Shared},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, atomic::Ordering},
};

/// What the Files page has, by id and name.
pub const KINDS: [(&str, &str); 7] = [
    ("worlds", "Worlds"),
    ("screenshots", "Screenshots"),
    ("packs", "Resource packs"),
    ("shaders", "Shaders"),
    ("themes", "Themes"),
    ("backups", "Backups"),
    ("logs", "Logs"),
];
const PAGE: usize = 50;
/// How many small pictures come at once.
const BATCH: usize = 6;

/// One line on the Files page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Its place below the data folder, which nothing else has.
    id: String,
    name: String,
    note: String,
    pub path: PathBuf,
    /// Where its picture is, or empty.
    art: PathBuf,
    bytes: u64,
    when: u64,
    /// It comes with Kestrel, so it can't go.
    fixed: bool,
    /// Something uses it, so it has to stay for now. Says what.
    pub held: String,
    /// A world backup that can come back.
    pub world: bool,
    /// The profile backup it is, with its profile and whether that is gone.
    backup: Option<(String, u64, bool)>,
}

/// What to list, with everything the list needs to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub kind: String,
    pub root: PathBuf,
    pub play: PathBuf,
    /// Names of the profiles that use a pack, shader or theme, by its name.
    pub uses: BTreeMap<String, Vec<String>>,
    /// Backups of profiles, which the library knows.
    pub backups: Vec<Row>,
}

/// The id of a line, when it changed and where its picture is.
pub type Wants = (String, u64, PathBuf);

/// Something that takes a while.
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    List(Listing),
    /// Only how many there are of each kind.
    Count(Vec<Listing>),
    /// Small pictures for lines of the list, each with its time.
    Pictures(String, Vec<Wants>),
    /// One picture as large as the window needs.
    Large(String, PathBuf),
    /// Which launchers are on this computer.
    Launchers,
    /// What Home shows of the game.
    Home {
        play: PathBuf,
        servers: Vec<Server>,
    },
    Recycle {
        name: String,
        path: PathBuf,
    },
    Unpack {
        zip: PathBuf,
        saves: PathBuf,
    },
    /// Look for a launcher in its usual place, or in a folder.
    Find {
        launcher: String,
        folder: Option<PathBuf>,
    },
    Look(Place),
    Copy {
        found: Arc<Found>,
        wanted: Wanted,
        game: PathBuf,
        stop: Stop,
    },
    /// Read a profile or theme that someone shared.
    Read(PathBuf),
    /// Look for a new version of Kestrel, or get it.
    Update(crate::update::Job),
    /// Who is playing on these.
    Ping(Vec<Server>),
    /// Packs from Modrinth.
    Shop(crate::shop::Job),
    /// Put a report online for others to read.
    Report(String),
    /// Put a file or folder from elsewhere where it belongs.
    Take {
        path: PathBuf,
        root: PathBuf,
        play: PathBuf,
    },
    Write {
        path: PathBuf,
        bytes: Arc<Vec<u8>>,
    },
}
#[derive(Debug)]
pub enum Done {
    Update(crate::update::Done),
    Shop(crate::shop::Done),
    Pinged(Vec<(u64, String)>),
    Listed(String, Vec<Row>),
    Counted(Vec<(String, usize)>),
    Pictures(String, Vec<(String, u64, Option<Picture>)>),
    Large(String, Option<Picture>),
    /// How many places to import from each launcher has.
    Launchers(Vec<(&'static str, usize)>),
    Home(home::Found),
    /// What to tell the player, and which kind of files changed.
    Said(Result<String>, &'static str),
    /// A file was written for the player.
    Wrote(Result<String>, PathBuf),
    Places(String, Vec<Place>),
    Looked(Found),
    Copied(Result<Copied>),
    Shared(Box<Result<Shared>>),
    /// Where a report can be read.
    Link(Result<String>),
}

impl Work {
    /// `hear` gets how far copying is.
    pub fn run(self, hear: &mut dyn FnMut(&Step)) -> Done {
        match self {
            Self::List(listing) => {
                let rows = list(&listing, true);
                Done::Listed(listing.kind, rows)
            }
            Self::Count(all) => {
                let one = |l: Listing| (l.kind.clone(), list(&l, false).len());
                Done::Counted(all.into_iter().map(one).collect())
            }
            Self::Pictures(kind, all) => {
                let packs = kind == "packs";
                let one = |(id, when, path): Wants| {
                    let drawn = if packs {
                        import::pack_picture(&path).and_then(|b| decode_small(&b, [128; 2]).ok())
                    } else {
                        home::picture(&path, [480, 300])
                    };
                    (id, when, drawn)
                };
                Done::Pictures(kind, all.into_iter().map(one).collect())
            }
            Self::Large(id, path) => Done::Large(id, home::picture(&path, [2200, 1400])),
            Self::Launchers => {
                let bases = bases();
                let count = |id| bases.as_ref().map_or(0, |b| import::places(id, b).len());
                Done::Launchers(LAUNCHERS.iter().map(|l| (l.0, count(l.0))).collect())
            }
            Self::Home { play, servers } => Done::Home(home::look(&play, &servers)),
            Self::Recycle { name, path } => {
                let done = recycle(&path).map(|()| format!("{name} is in {BIN}."));
                let done = done.map_err(|e| format!("{name} could not be deleted. {e}"));
                Done::Said(done, "")
            }
            Self::Unpack { zip, saves } => {
                let back = import::unpack_world(&zip, &saves).map(|folder| {
                    let world = import::world(&folder).unwrap_or_default();
                    format!("{} is back, beside the worlds you have.", world.name)
                });
                Done::Said(back.map_err(|e| e.to_string()), "worlds")
            }
            Self::Find { launcher, folder } => {
                let places = match folder {
                    Some(folder) => import::places_in(&folder),
                    None => bases().map_or_else(Vec::new, |b| import::places(&launcher, &b)),
                };
                Done::Places(launcher, places)
            }
            Self::Look(place) => {
                let found = import::look(&place);
                Done::Looked(found)
            }
            Self::Copy {
                found,
                wanted,
                game,
                stop,
            } => {
                let mut shown = None;
                let mut step = |s: &Step| {
                    // More often than this is more than anyone can see.
                    let now = (s.kind, s.index, s.done * 200 / s.total.max(1));
                    if shown != Some(now) {
                        shown = Some(now);
                        hear(s);
                    }
                    !stop.0.load(Ordering::Relaxed)
                };
                let done = import::copy(&found, wanted, &game, &mut step);
                Done::Copied(done.map_err(|e| e.to_string()))
            }
            Self::Update(job) => Done::Update(job.run()),
            Self::Ping(servers) => Done::Pinged(crate::ping::all(servers)),
            Self::Shop(job) => Done::Shop(job.run()),
            Self::Report(text) => Done::Link(kestrel_stock::share_log(&text)),
            Self::Read(path) => Done::Shared(Box::new(read_shared(&path))),
            Self::Take { path, root, play } => match take(&path, &root, &play) {
                Ok((say, kind)) => Done::Said(Ok(say), kind),
                Err(e) => Done::Said(Err(e), ""),
            },
            Self::Write { path, bytes } => {
                let name = file_name(&path);
                let done = kestrel_store::write_whole(&path, &bytes);
                let done = done.map(|()| format!("{name} is saved."));
                Done::Wrote(
                    done.map_err(|e| format!("Could not save {name}. {e}")),
                    path,
                )
            }
        }
    }
}

/// Where other launchers are. Tests have their own, so they never read real ones.
fn bases() -> Option<import::Bases> {
    #[cfg(test)]
    return tests::BASES.with(|b| b.borrow().clone());
    #[cfg(not(test))]
    import::Bases::find()
}

pub fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}
pub fn size(bytes: u64) -> String {
    let n = bytes as f64;
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1024)),
        1_000_000..10_000_000 => format!("{:.1} MB", n / 1e6),
        10_000_000..1_000_000_000 => format!("{:.0} MB", n / 1e6),
        _ => format!("{:.1} GB", n / 1e9),
    }
}
/// Names as people say them, such as "Valley, Skyblock and 3 more".
pub fn names(all: &[&str]) -> String {
    match all {
        [] => String::new(),
        [one] => (*one).into(),
        [first @ .., last] if all.len() <= 3 => format!("{} and {last}", first.join(", ")),
        _ => format!("{} and {} more", all[..2].join(", "), all.len() - 2),
    }
}
pub fn weigh(path: &Path) -> (u64, u64) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if !meta.is_dir() {
        return (meta.len(), import::changed(&meta));
    }
    let (mut bytes, mut left, mut seen) = (0, vec![path.to_path_buf()], 0);
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            seen += 1;
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() && seen < 200_000 {
                left.push(entry.path());
            } else if meta.is_file() {
                bytes += meta.len();
            }
        }
    }
    (bytes, import::changed(&meta))
}

/// `whole` also weighs them, which takes longer.
fn list(l: &Listing, whole: bool) -> Vec<Row> {
    let now = kestrel_store::own::now();
    let since = |when: u64| now.saturating_sub(when);
    let mut rows = Vec::new();
    let mut each = |folder: PathBuf, make: &dyn Fn(&mut Row) -> bool| {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let link = fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink());
            if link || file_name(&path).starts_with('.') {
                continue;
            }
            let mut row = Row {
                id: path
                    .strip_prefix(&l.root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/"),
                name: file_name(&path),
                path,
                ..Row::default()
            };
            // Weighing a folder is slow, so only what is shown gets it.
            if make(&mut row) {
                if whole {
                    let when;
                    (row.bytes, when) = weigh(&row.path);
                    if row.when == 0 {
                        row.when = when;
                    }
                }
                rows.push(row);
            }
        }
    };
    let used = |row: &mut Row, name: &str| {
        let who: Vec<_> = l.uses.get(name).into_iter().flatten().collect();
        let who: Vec<_> = who.iter().map(|w| w.as_str()).collect();
        if who.is_empty() {
            row.note = "Not in use".into();
        } else {
            row.held = names(&who);
            row.note = format!("In use by {}", row.held);
        }
    };
    match &*l.kind {
        "worlds" => each(l.play.join("saves"), &|row| {
            if !row.path.is_dir() {
                return false;
            }
            row.art = row.path.join("kestrel.jpg");
            row.note = match import::world(&row.path) {
                None if row.path.join("level.dat").exists() => "Can't be read".into(),
                None => return false,
                Some(world) => {
                    row.when = (world.played / 1000).max(0) as u64;
                    let mode = match world.mode {
                        _ if world.hardcore => "Hardcore",
                        0 => "Survival",
                        1 => "Creative",
                        2 => "Adventure",
                        _ => "Spectator",
                    };
                    let newer = if world.newer {
                        ", made by a newer Minecraft"
                    } else {
                        ""
                    };
                    if world.name.trim() != row.name {
                        row.name = world.name;
                    }
                    format!("{mode}{newer}, {}", ago("played", since(row.when)))
                }
            };
            true
        }),
        "screenshots" => each(l.play.join("screenshots"), &|row| {
            let (stem, end) = row.name.rsplit_once('.').unwrap_or((&row.name, ""));
            let picture = ["png", "jpg", "jpeg"].contains(&&*end.to_lowercase());
            row.name = stem.into();
            row.art.clone_from(&row.path);
            picture && row.path.is_file()
        }),
        "packs" => each(l.play.join("resourcepacks"), &|row| {
            let Some(format) = import::pack(&row.path) else {
                return false;
            };
            row.art.clone_from(&row.path);
            let whole = row.name.clone();
            used(row, &whole);
            if format != 1 {
                row.note += ", made for another version";
            }
            row.name = whole.strip_suffix(".zip").unwrap_or(&whole).into();
            true
        }),
        "shaders" => each(l.play.join("shaders"), &|row| {
            let name = row.name.clone();
            used(row, &name);
            row.path.join("pack.json").is_file()
        }),
        "themes" => each(l.root.join("themes"), &|row| {
            let name = format!("my/{}", row.name);
            used(row, &name);
            row.path.join(kestrel_interface::theme::ENTRY).is_file()
        }),
        "backups" => {
            each(l.play.join("backups"), &|row| {
                row.world = true;
                let whole = std::mem::take(&mut row.name);
                let stem = whole.strip_suffix(".zip").unwrap_or_default();
                // The game adds the date and time to the world's name.
                let short = stem.len().checked_sub(20).and_then(|n| stem.get(..n));
                row.name = short.filter(|s| !s.is_empty()).unwrap_or(stem).into();
                row.note = "World backup".into();
                !stem.is_empty()
            });
            each(l.root.join("backups"), &|row| {
                let old = row.name.starts_with("before-profiles");
                row.name = "Your old files".into();
                row.note = "Before the update to profiles".into();
                old
            });
        }
        "logs" => {
            each(l.root.join("logs"), &|row| {
                row.name = format!("Start of the game, {}", row.name);
                row.path.is_file()
            });
            each(l.play.join("logs"), &|row| {
                row.name = match &*row.name {
                    "latest.log" => "Last game".into(),
                    other => format!("Earlier game, {other}"),
                };
                row.path.is_file()
            });
            each(l.play.join("crash-reports"), &|row| {
                let name = row.name.trim_start_matches("crash-");
                row.name = format!("Crash, {name}");
                row.path.is_file()
            });
        }
        _ => {}
    }
    for row in &mut rows {
        let more = match &*l.kind {
            "worlds" => String::new(),
            "packs" | "shaders" | "themes" => String::new(),
            _ => ago(
                if row.note.is_empty() { "Made" } else { "made" },
                since(row.when),
            ),
        };
        let parts = [row.note.clone(), more, size(row.bytes)];
        let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        row.note = parts.join(", ");
    }
    // Worlds can have the same name. Their folders never do.
    if l.kind == "worlds" {
        let mut count = BTreeMap::new();
        for row in &rows {
            *count.entry(row.name.clone()).or_insert(0) += 1;
        }
        for row in rows.iter_mut().filter(|r| count[&r.name] > 1) {
            row.name = format!("{} in {}", row.name, file_name(&row.path));
        }
    }
    rows.extend(l.backups.iter().filter(|_| l.kind == "backups").cloned());
    // Packs and themes have names to look for. What piles up is newest first.
    if ["packs", "shaders", "themes"].contains(&&*l.kind) {
        rows.sort_by_key(|r| r.name.to_lowercase());
    } else {
        rows.sort_by(|a, b| (b.when, &a.name).cmp(&(a.when, &b.name)));
    }
    let shipped = |name: &str| Row {
        id: format!("kestrel/{name}"),
        name: name.into(),
        note: "Comes with Kestrel".into(),
        fixed: true,
        ..Row::default()
    };
    match &*l.kind {
        "shaders" => rows.insert(0, shipped("Kestrel")),
        "themes" => {
            for (at, name) in themes::shipped().enumerate() {
                rows.insert(at, shipped(name));
            }
        }
        _ => {}
    }
    rows
}
/// A line for a backup of a profile.
pub fn backup(path: PathBuf, profile: u64, gone: bool, name: &str, note: String, made: u64) -> Row {
    let id = file_name(&path);
    Row {
        path,
        id: format!("backups/{id}"),
        name: name.into(),
        note,
        when: made,
        backup: Some((id, profile, gone)),
        ..Row::default()
    }
}

impl Row {
    /// What to call it in a message.
    pub fn told(&self) -> String {
        if self.backup.is_some() || self.world {
            format!("The backup of {}", self.name)
        } else {
            self.name.clone()
        }
    }
    pub fn stays(&self) -> bool {
        self.fixed
    }
}

/// The Files page.
#[derive(Default)]
pub struct Files {
    pub kind: String,
    query: String,
    shown: usize,
    rows: Vec<Row>,
    looking: bool,
    counts: BTreeMap<String, usize>,
    /// When each line with a picture changed, and the picture if it has one.
    art: BTreeMap<String, (u64, Option<Shown>)>,
    /// Pictures are being read.
    reading: bool,
    /// The line whose large picture shows, and that picture once it is there.
    large: (String, Option<Shown>),
    /// Counts every picture there ever was, so that no name comes twice.
    round: u64,
}
/// A picture under the name that themes have for it.
type Shown = (String, Rc<Picture>);
impl Files {
    /// Another kind of files is about to show.
    pub fn show(&mut self, kind: &str) -> Result<()> {
        if !KINDS.iter().any(|k| k.0 == kind) {
            return Err(format!("There is no kind of files called {kind}."));
        }
        if self.kind != kind {
            self.rows.clear();
            self.query.clear();
            self.shown = PAGE;
            self.art.clear();
        }
        self.kind = kind.into();
        self.looking = true;
        Ok(())
    }
    pub fn find(&mut self, query: &str) {
        self.query = query.to_lowercase();
        self.shown = PAGE;
    }
    pub fn more(&mut self) {
        self.shown += PAGE;
    }
    pub fn listed(&mut self, kind: &str, rows: Vec<Row>) {
        if kind == self.kind {
            self.counts.insert(kind.into(), rows.len());
            self.rows = rows;
            self.looking = false;
        }
    }
    pub fn counted(&mut self, all: Vec<(String, usize)>) {
        self.counts.extend(all);
    }
    pub fn count(&self, kind: &str) -> usize {
        self.counts.get(kind).copied().unwrap_or(0)
    }
    /// The lines that fit the search.
    fn fitting(&self) -> impl Iterator<Item = &Row> {
        let query = self.query.trim();
        let all = self.rows.iter();
        all.filter(move |r| r.name.to_lowercase().contains(query))
    }
    /// The next pictures to read, if any line that shows still needs one.
    pub fn wants(&mut self) -> Option<Work> {
        if self.reading {
            return None;
        }
        let known = |r: &Row| self.art.get(&r.id).is_some_and(|a| a.0 == r.when);
        let all = self.fitting().take(self.shown);
        let all = all.filter(|r| !r.art.as_os_str().is_empty() && !known(r));
        let all: Vec<_> = all
            .take(BATCH)
            .map(|r| (r.id.clone(), r.when, r.art.clone()))
            .collect();
        self.reading = !all.is_empty();
        self.reading.then(|| Work::Pictures(self.kind.clone(), all))
    }
    fn name(&mut self, place: &str) -> String {
        self.round += 1;
        format!("{LIVE}{place} {}", self.round)
    }
    pub fn drawn(&mut self, kind: &str, all: Vec<(String, u64, Option<Picture>)>) {
        self.reading = false;
        if kind != self.kind {
            return;
        }
        for (id, when, drawn) in all {
            // A line keeps its place, so an older picture of it goes away.
            let place = self.rows.iter().position(|r| r.id == id).unwrap_or(0);
            let drawn = drawn.map(|d| (self.name(&format!("file{place}")), Rc::new(d)));
            self.art.insert(id, (when, drawn));
        }
    }
    /// Show one picture large.
    pub fn look(&mut self, id: &str) -> Result<Work> {
        let row = self.row(id)?;
        let work = Work::Large(row.id.clone(), row.art.clone());
        self.large = (id.into(), None);
        Ok(work)
    }
    pub fn enlarged(&mut self, id: &str, drawn: Option<Picture>) {
        if self.large.0 == id {
            self.large.1 = drawn.map(|d| (self.name("large"), Rc::new(d)));
        }
    }
    pub fn pictures(&self) -> impl Iterator<Item = &Shown> {
        let small = self.art.values().filter_map(|a| a.1.as_ref());
        small.chain(&self.large.1)
    }
    pub fn row(&self, id: &str) -> Result<&Row> {
        let row = self.rows.iter().find(|r| r.id == id);
        row.ok_or("That file is no longer there.".into())
    }
    pub fn data(&self) -> Value {
        let all: Vec<_> = self.fitting().collect();
        let name = |s: Option<&Shown>| Value::from(s.map_or("", |s| &s.0));
        let total: u64 = all.iter().map(|r| r.bytes).sum();
        let row = |r: &&Row| {
            let (backup, profile, gone) = r.backup.clone().unwrap_or_default();
            Value::map([
                ("id", r.id.as_str().into()),
                ("name", r.name.as_str().into()),
                ("note", r.note.as_str().into()),
                (
                    "picture",
                    name(self.art.get(&r.id).and_then(|a| a.1.as_ref())),
                ),
                ("fixed", r.fixed.into()),
                ("held", r.held.as_str().into()),
                ("world", r.world.into()),
                ("backup", backup.as_str().into()),
                ("profile", (profile as f64).into()),
                ("gone", gone.into()),
            ])
        };
        let total = if total == 0 {
            String::new()
        } else {
            size(total)
        };
        Value::map([
            ("kind", self.kind.as_str().into()),
            ("rows", all.iter().take(self.shown).map(row).collect()),
            ("count", (all.len() as f64).into()),
            ("more", (all.len() > self.shown).into()),
            ("total", total.as_str().into()),
            ("looking", (self.looking && self.rows.is_empty()).into()),
            ("bin", BIN.into()),
            ("large", name(self.large.1.as_ref())),
        ])
    }
}

fn read_shared(path: &Path) -> Result<Shared> {
    let shared = share::read(path).map_err(|e| e.to_string())?;
    // A theme has to work here before it can be added.
    if !shared.theme_files.is_empty() {
        themes::try_out(&shared.theme_files)
            .map_err(|e| format!("Its theme doesn't work with this Kestrel. {e}"))?;
    }
    Ok(shared)
}

/// Someone dropped a file on the window. Returns what to say and what changed.
fn take(path: &Path, root: &Path, play: &Path) -> Result<(String, &'static str)> {
    let name = file_name(path);
    if let Some(done) = import::take(path, play) {
        let (mut say, kind) = done?;
        if kind == "packs" {
            say.push_str(" Turn it on in the game, under Resource packs.");
        }
        return Ok((say, kind));
    }
    if path.join(kestrel_interface::theme::ENTRY).is_file() {
        let files = share::theme_files(path).map_err(|e| e.to_string())?;
        let id = themes::install(root, &name, &files)?;
        let say = format!(
            "{} is in your themes. Choose it in Settings.",
            themes::name(&id)
        );
        return Ok((say, "themes"));
    }
    Err(format!(
        "Kestrel doesn't know what to do with {name}. It takes worlds, resource packs, plugins, profiles and themes."
    ))
}

/// Where deleted files go.
pub const BIN: &str = if cfg!(all(windows, not(test))) {
    "the Recycle Bin"
} else {
    "the folder called deleted files"
};
#[cfg(all(windows, not(test)))]
pub fn recycle(path: &Path) -> Result<()> {
    kestrel_store::recycle(path)
}
#[cfg(not(all(windows, not(test))))]
pub fn recycle(path: &Path) -> Result<()> {
    // Kestrel's data is the folder with the launcher's own settings in it.
    let root = path
        .ancestors()
        .find(|p| p.join("launcher.json").is_file())
        .ok_or("It isn't one of Kestrel's files.")?;
    let bin = root.join("deleted files");
    let gone = fs::create_dir_all(&bin)
        .and_then(|()| fs::rename(path, import::free_name(&bin, &file_name(path))));
    gone.map_err(|e| e.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// Where the launchers of a test are.
        pub static BASES: RefCell<Option<import::Bases>> = const { RefCell::new(None) };
    }

    #[test]
    fn sizes_and_names_read_well() {
        let sizes = [0, 1, 2048, 1_234_567, 48_000_000, 2_340_000_000].map(size);
        assert_eq!(sizes, ["0 KB", "1 KB", "2 KB", "1.2 MB", "48 MB", "2.3 GB"]);
        assert_eq!(names(&["a", "b", "c"]), "a, b and c");
        assert_eq!(names(&["a", "b", "c", "d"]), "a, b and 2 more");
    }
}
