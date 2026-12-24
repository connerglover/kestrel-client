//! Brings worlds, packs, screenshots and settings over from another launcher.
//! It only looks in the place the player picked, and never changes anything there.
use crate::{Error, Result, disk, minecraft};
use flate2::read::GzDecoder;
use std::{
    collections::HashSet,
    fs, io,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

/// Launchers the player can pick, by id and name.
pub const LAUNCHERS: [(&str, &str); 7] = [
    ("minecraft", "Minecraft"),
    ("lunar", "Lunar"),
    ("badlion", "Badlion"),
    ("feather", "Feather"),
    ("prism", "Prism"),
    ("modrinth", "Modrinth"),
    ("multimc", "MultiMC"),
];
const MOST: usize = 200;
const FILES: usize = 200_000;
const DEEP: usize = 24;
const OPTIONS: &str = "options.txt";
/// Copies are put together here, so an interruption never leaves half a world.
const STAGE: &str = "importing";

/// Folders where programs keep their data for this person.
#[derive(Clone, Debug, Default)]
pub struct Bases {
    home: PathBuf,
    /// `%APPDATA%`, `~/Library/Application Support` or `~/.local/share`.
    data: PathBuf,
}
impl Bases {
    pub fn find() -> Option<Self> {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        let data = if cfg!(windows) {
            var("APPDATA")?
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support")
        } else {
            home.join(".local/share")
        };
        Some(Self { home, data })
    }
    #[doc(hidden)]
    pub fn at(root: &Path) -> Self {
        Self {
            home: root.join("home"),
            data: root.join("data"),
        }
    }
    fn minecraft(&self) -> PathBuf {
        if cfg!(windows) {
            self.data.join(".minecraft")
        } else if cfg!(target_os = "macos") {
            self.data.join("minecraft")
        } else {
            self.home.join(".minecraft")
        }
    }
}

/// One folder that a game plays in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    /// The version of Minecraft, if the launcher says.
    pub version: String,
    pub folder: PathBuf,
}
impl Place {
    fn new(name: &str, folder: PathBuf) -> Self {
        Self {
            name: name.chars().filter(|c| !c.is_control()).take(80).collect(),
            version: String::new(),
            folder,
        }
    }
}

/// A folder that isn't a link to somewhere else.
fn folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}
fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}
fn inside(path: &Path) -> Vec<fs::DirEntry> {
    let all = fs::read_dir(path).into_iter().flatten().flatten();
    let mut all: Vec<_> = all.take(5000).collect();
    all.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    all
}
fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}
/// Whether a game kept something here.
fn played(path: &Path) -> bool {
    path.join(OPTIONS).is_file()
        || ["saves", "resourcepacks", "screenshots"]
            .iter()
            .any(|n| folder(&path.join(n)))
}

/// Prism and MultiMC give every instance a folder with the game's one inside.
fn instance(path: &Path) -> Option<Place> {
    let mut games = [".minecraft", "minecraft"].iter().map(|n| path.join(n));
    let game = games.find(|g| folder(g) && played(g))?;
    let mut place = Place::new(&name(path), game);
    if let Ok(text) = disk::read(&path.join("instance.cfg"), 1 << 20) {
        let text = String::from_utf8_lossy(&text).into_owned();
        if let Some(own) = text.lines().find_map(|l| l.strip_prefix("name=")) {
            place.name = Place::new(own.trim(), PathBuf::new()).name;
        }
    }
    let parts = disk::read(&path.join("mmc-pack.json"), 1 << 20).ok();
    let parts = parts.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let parts = parts.as_ref().and_then(|p| p["components"].as_array());
    let version = parts
        .into_iter()
        .flatten()
        .find(|c| c["uid"] == "net.minecraft")
        .and_then(|c| c["version"].as_str());
    place.version = version.unwrap_or_default().chars().take(24).collect();
    Some(place)
}
fn below(path: &Path, find: impl Fn(&Path) -> Option<Place>) -> Vec<Place> {
    let all = inside(path).into_iter().map(|e| e.path());
    all.filter(|p| folder(p))
        .filter_map(|p| find(&p))
        .take(MOST)
        .collect()
}
fn plain(path: &Path) -> Option<Place> {
    played(path).then(|| Place::new(&name(path), path.into()))
}

/// Folders of a launcher in its usual place. Empty when it isn't there.
pub fn places(launcher: &str, bases: &Bases) -> Vec<Place> {
    let data = |n: &str| bases.data.join(n);
    // These play in Minecraft's own folder unless told otherwise.
    let shared = |own: PathBuf, title: &str| {
        let game = bases.minecraft();
        let there = folder(&own) && folder(&game) && played(&game);
        there
            .then(|| Place::new(title, game))
            .into_iter()
            .collect::<Vec<_>>()
    };
    match launcher {
        "minecraft" => {
            let game = bases.minecraft();
            let there = folder(&game) && played(&game);
            let found = there.then(|| Place::new("Minecraft", game));
            found.into_iter().collect()
        }
        "lunar" => {
            let own = bases.home.join(".lunarclient");
            let mut all = shared(own.clone(), "Minecraft's folder");
            for folder in ["profiles", "offline"] {
                all.extend(below(&own.join(folder), plain));
            }
            all
        }
        "badlion" => shared(data("Badlion Client"), "Minecraft's folder"),
        "feather" => {
            let own = [data(".feather"), bases.home.join(".feather")];
            let own = own.into_iter().find(|p| folder(p));
            own.map_or(Vec::new(), |own| shared(own, "Minecraft's folder"))
        }
        "prism" => below(&data("PrismLauncher").join("instances"), instance),
        "modrinth" => {
            let own = ["ModrinthApp", "com.modrinth.theseus"].map(data);
            let mut own = own.iter().map(|p| below(&p.join("profiles"), plain));
            own.find(|p| !p.is_empty()).unwrap_or_default()
        }
        // MultiMC is a folder the player put anywhere.
        _ => Vec::new(),
    }
}
/// What a folder that the player chose has. It can be a game's own folder, one
/// instance, or a launcher with several of them.
pub fn places_in(path: &Path) -> Vec<Place> {
    if !folder(path) {
        return Vec::new();
    }
    if played(path) {
        let mut place = Place::new(&name(path), path.into());
        if [".minecraft", "minecraft"].contains(&&*place.name) {
            // The folder around it has the name that the player gave it.
            let outer = path.parent().and_then(instance);
            place = outer.unwrap_or(place);
        }
        return vec![place];
    }
    if let Some(one) = instance(path) {
        return vec![one];
    }
    let either = |p: &Path| instance(p).or_else(|| plain(p));
    for at in [path.join("instances"), path.join("profiles"), path.into()] {
        let all = below(&at, either);
        if !all.is_empty() {
            return all;
        }
    }
    Vec::new()
}

/// Something that can be copied as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: usize,
}
/// What a place has to offer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Lines for the profile, without and with the keys.
    settings: Vec<(String, String)>,
    keys: Vec<(String, String)>,
    pub fov: f64,
    pub chunks: u32,
    pub other_keys: usize,
    pub worlds: Vec<Item>,
    /// Worlds that a newer Minecraft made, which 1.8.9 would damage.
    pub newer_worlds: usize,
    pub packs: Vec<Item>,
    /// Packs for other versions.
    pub other_packs: usize,
    pub shots: Vec<Item>,
}
impl Found {
    pub fn has_settings(&self) -> bool {
        !self.settings.is_empty()
    }
    pub fn has_keys(&self) -> bool {
        !self.keys.is_empty()
    }
    pub fn empty(&self) -> bool {
        !self.has_settings()
            && !self.has_keys()
            && self.worlds.is_empty()
            && self.packs.is_empty()
            && self.shots.is_empty()
    }
    /// The options that go into a profile.
    pub fn lines(&self, settings: bool, keys: bool) -> Vec<(String, String)> {
        let settings = self.settings.iter().filter(|_| settings);
        let keys = self.keys.iter().filter(|_| keys);
        settings.chain(keys).cloned().collect()
    }
}

/// Every file below, with its size. Links and what belongs to a running game are
/// left out.
fn walk(root: &Path, each: &mut dyn FnMut(&Path, u64) -> Result<()>) -> Result<()> {
    let mut left = vec![(root.to_path_buf(), 0)];
    let mut count = 0;
    while let Some((next, depth)) = left.pop() {
        for entry in fs::read_dir(&next)? {
            let entry = entry?;
            let (path, meta) = (entry.path(), entry.metadata()?);
            count += 1;
            if count > FILES || depth > DEEP {
                return Err(Error::TooLarge);
            }
            if linked(&meta) || entry.file_name() == "session.lock" {
                continue;
            }
            if meta.is_dir() {
                left.push((path, depth + 1));
            } else if meta.is_file() {
                each(&path, meta.len())?;
            }
        }
    }
    Ok(())
}
fn item(name: String, path: PathBuf) -> Option<Item> {
    let meta = fs::symlink_metadata(&path).ok()?;
    let (mut bytes, mut files) = (meta.len(), 1);
    if meta.is_dir() {
        (bytes, files) = (0, 0);
        walk(&path, &mut |_, size| {
            bytes += size;
            files += 1;
            Ok(())
        })
        .ok()?;
    }
    Some(Item {
        name,
        path,
        bytes,
        files,
    })
}

/// Look at what a place has. Nothing is changed or remembered.
pub fn look(place: &Place) -> Found {
    let mut found = Found::default();
    let game = &place.folder;
    if let Ok(text) = disk::read(&game.join(OPTIONS), 1 << 20) {
        let all = minecraft::foreign(&text);
        (found.keys, found.settings) = all.into_iter().partition(|(k, _)| k.starts_with("key_"));
        let number = |id: &str| {
            let line = found.settings.iter().find(|l| l.0 == id);
            line.and_then(|l| l.1.parse::<f64>().ok())
        };
        found.fov = (number("fov").unwrap_or(0.) * 40. + 70.).round();
        found.chunks = number("renderDistance").unwrap_or(12.) as u32;
        let fresh = minecraft::own(&[]);
        let other = |l: &&(String, String)| fresh.get(&l.0) != Some(&l.1);
        found.other_keys = found.keys.iter().filter(other).count();
    }
    let at = |name: &str| game.join(name);
    if folder(&at("saves")) {
        for entry in inside(&at("saves")) {
            let path = entry.path();
            if !folder(&path) {
                continue;
            }
            match world(&path) {
                Some(w) if w.newer => found.newer_worlds += 1,
                Some(w) => found.worlds.extend(item(w.name, path)),
                None => {}
            }
        }
    }
    if folder(&at("resourcepacks")) {
        for entry in inside(&at("resourcepacks")) {
            let path = entry.path();
            match pack(&path) {
                Some(1) => {
                    let whole = name(&path);
                    let short = whole.strip_suffix(".zip").unwrap_or(&whole);
                    found.packs.extend(item(short.into(), path));
                }
                Some(_) => found.other_packs += 1,
                None => {}
            }
        }
    }
    if folder(&at("screenshots")) {
        for entry in inside(&at("screenshots")) {
            let path = entry.path();
            let picture = path.extension().is_some_and(|e| {
                let e = e.to_string_lossy().to_lowercase();
                ["png", "jpg", "jpeg"].contains(&&*e)
            });
            let real = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !linked(&m));
            if picture && real {
                found.shots.extend(item(name(&path), path));
            }
        }
    }
    found
}

/// The format a resource pack says it is made for.
pub fn pack(path: &Path) -> Option<u32> {
    let meta = fs::symlink_metadata(path).ok().filter(|m| !linked(m))?;
    let text = if meta.is_dir() {
        disk::read(&path.join("pack.mcmeta"), 1 << 16).ok()?
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
        let file = zip.by_name("pack.mcmeta").ok()?;
        let mut text = Vec::new();
        file.take(1 << 16).read_to_end(&mut text).ok()?;
        text
    } else {
        return None;
    };
    // Many packs have line breaks that a strict reader refuses, but the game doesn't.
    let text = String::from_utf8_lossy(&text);
    let rest = &text[text.find("\"pack_format\"")? + 13..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let digits = rest.chars().take_while(char::is_ascii_digit);
    digits.take(6).collect::<String>().parse().ok()
}

/// The picture of a resource pack.
pub fn pack_picture(path: &Path) -> Option<Vec<u8>> {
    const MOST: usize = 4 << 20;
    if path.is_dir() {
        return disk::read(&path.join("pack.png"), MOST).ok();
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let file = zip.by_name("pack.png").ok()?;
    let mut bytes = Vec::new();
    file.take(MOST as u64).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// What a world's own file says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    pub name: String,
    pub mode: i32,
    pub hardcore: bool,
    /// Milliseconds since 1970.
    pub played: i64,
    /// It was made by a Minecraft that is newer than 1.8.9.
    pub newer: bool,
}
pub fn world(path: &Path) -> Option<World> {
    let bytes = ["level.dat", "level.dat_old"];
    let mut bytes = bytes
        .iter()
        .filter_map(|n| disk::read(&path.join(n), 4 << 20).ok());
    let read = |bytes: Vec<u8>| {
        let mut plain = Vec::new();
        let unpacked = GzDecoder::new(&bytes[..]).take(32 << 20);
        { unpacked }.read_to_end(&mut plain).ok()?;
        level(&plain)
    };
    let mut world = bytes.find_map(read)?;
    if world.name.trim().is_empty() {
        world.name = name(path);
    }
    Some(world)
}

/// Steps through Minecraft's own data format without keeping any of it.
struct Nbt<'a>(&'a [u8]);
impl<'a> Nbt<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }
    fn number(&mut self, size: usize) -> Option<i64> {
        let bytes = self.take(size)?;
        let first = i64::from(*bytes.first()? as i8);
        Some(bytes[1..].iter().fold(first, |n, b| n << 8 | i64::from(*b)))
    }
    fn count(&mut self) -> Option<usize> {
        self.number(4)?.try_into().ok()
    }
    fn text(&mut self) -> Option<String> {
        let size = self.number(2)? as u16;
        let bytes = self.take(size.into())?;
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
    fn skip(&mut self, kind: u8, depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        let size = match kind {
            1 => 1,
            2 => 2,
            3 | 5 => 4,
            4 | 6 => 8,
            7 => self.count()?,
            8 => return self.text().map(drop),
            9 => {
                let (kind, count) = (self.take(1)?[0], self.count()?);
                // A list of nothing has no size, so its count can't be trusted.
                if kind == 0 {
                    return Some(());
                }
                for _ in 0..count {
                    self.skip(kind, depth + 1)?;
                }
                return Some(());
            }
            10 => {
                while let Some((kind, _)) = self.next()? {
                    self.skip(kind, depth + 1)?;
                }
                return Some(());
            }
            11 => self.count()?.checked_mul(4)?,
            12 => self.count()?.checked_mul(8)?,
            _ => return None,
        };
        self.take(size).map(drop)
    }
    /// The kind and name of the next value, or `None` at the end of a group.
    #[allow(clippy::should_implement_trait)]
    fn next(&mut self) -> Option<Option<(u8, String)>> {
        match self.take(1)?[0] {
            0 => Some(None),
            kind => Some(Some((kind, self.text()?))),
        }
    }
}
fn level(bytes: &[u8]) -> Option<World> {
    let mut nbt = Nbt(bytes);
    let (10, _) = nbt.next()?? else { return None };
    while let Some((kind, name)) = nbt.next()? {
        if (kind, &*name) != (10, "Data") {
            nbt.skip(kind, 0)?;
            continue;
        }
        let mut world = World::default();
        while let Some((kind, name)) = nbt.next()? {
            match (kind, &*name) {
                (8, "LevelName") => world.name = nbt.text()?,
                (3, "GameType") => world.mode = nbt.number(4)? as i32,
                (1, "hardcore") => world.hardcore = nbt.number(1)? != 0,
                (4, "LastPlayed") => world.played = nbt.number(8)?,
                // The first version that wrote this came after 1.8.9.
                (_, "DataVersion") => {
                    world.newer = true;
                    nbt.skip(kind, 0)?;
                }
                _ => nbt.skip(kind, 0)?,
            }
        }
        return Some(world);
    }
    None
}

/// Which parts the player wants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub worlds: bool,
    pub packs: bool,
    pub shots: bool,
}
/// How far copying is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// `worlds`, `packs` or `screenshots`.
    pub kind: &'static str,
    pub index: usize,
    pub count: usize,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub total: u64,
}
/// What was copied, and names of what could not be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub files: usize,
    pub stopped: bool,
    pub failed: Vec<String>,
}

/// A name in `folder` that nothing has yet, such as `Valley 2`.
pub fn free_name(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    // It has to be new, even beside a link that leads nowhere.
    let taken = |p: &Path| fs::symlink_metadata(p).is_ok();
    if !taken(&path) {
        return path;
    }
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && end.len() <= 4 => (stem, format!(".{end}")),
        _ => (name, String::new()),
    };
    let mut names = (2..).map(|n| folder.join(format!("{stem} {n}{end}")));
    names.find(|p| !taken(p)).unwrap_or(path)
}

/// Copy into the game's folder. `step` hears how far it is and returns false to
/// stop. What was whole by then stays.
pub fn copy(
    found: &Found,
    wanted: Wanted,
    game: &Path,
    step: &mut dyn FnMut(&Step) -> bool,
) -> Result<Copied> {
    let kinds = [
        ("worlds", "saves", &found.worlds, wanted.worlds),
        ("packs", "resourcepacks", &found.packs, wanted.packs),
        ("screenshots", "screenshots", &found.shots, wanted.shots),
    ];
    let stage = game.join(STAGE);
    let clear = || match fs::remove_dir_all(&stage) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    clear()?;
    fs::create_dir_all(&stage)?;
    let mut out = Copied::default();
    let mut now = Step::default();
    let picked = kinds.iter().filter(|k| k.3);
    now.total = picked.flat_map(|k| k.2).map(|i| i.bytes).sum();
    'all: for (kind, to, items, on) in kinds {
        if !on || items.is_empty() {
            continue;
        }
        let to = game.join(to);
        fs::create_dir_all(&to)?;
        // Pictures that came over before don't come twice.
        let mut have = HashSet::new();
        if kind != "worlds" {
            for entry in fs::read_dir(&to)?.flatten() {
                let size = entry.metadata().map_or(0, |m| m.len());
                have.insert((name(&entry.path()), size));
            }
        }
        (now.kind, now.count) = (kind, items.len());
        for (index, item) in items.iter().enumerate() {
            (now.index, now.size) = (index + 1, item.bytes);
            now.name.clone_from(&item.name);
            let before = now.done;
            if !step(&now) {
                out.stopped = true;
                break 'all;
            }
            let same = item.path.is_file() && have.contains(&(name(&item.path), item.bytes));
            if !same {
                let staged = stage.join("next");
                match copy_item(&item.path, &staged, &mut now, step) {
                    Ok(Some(files)) => {
                        fs::rename(&staged, free_name(&to, &name(&item.path)))?;
                        out.files += files;
                    }
                    Ok(None) => {
                        out.stopped = true;
                        break 'all;
                    }
                    // A full disk ends everything. A file that can't be read only
                    // leaves out what it belongs to.
                    Err(Error::Io(e)) if e.kind() == io::ErrorKind::StorageFull => {
                        let _ = clear();
                        return Err(Error::Io(e));
                    }
                    Err(_) => {
                        out.failed.push(item.name.clone());
                        clear()?;
                        fs::create_dir_all(&stage)?;
                    }
                }
            }
            now.done = before + item.bytes;
        }
    }
    let _ = clear();
    Ok(out)
}
/// Returns how many files there were, or `None` when the player stopped it.
fn copy_item(
    from: &Path,
    to: &Path,
    now: &mut Step,
    step: &mut dyn FnMut(&Step) -> bool,
) -> Result<Option<usize>> {
    let mut all = Vec::new();
    if from.is_dir() {
        walk(from, &mut |path, _| {
            all.push(path.to_path_buf());
            Ok(())
        })?;
        fs::create_dir_all(to)?;
    } else {
        all.push(from.into());
    }
    for path in &all {
        let below = path.strip_prefix(from).unwrap_or(Path::new(""));
        let to = if below.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(below)
        };
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        // Only the contents come over, without marks such as read-only.
        let mut old = fs::File::open(path)?;
        let mut new = fs::File::create(&to)?;
        let mut part = vec![0; 1 << 20];
        loop {
            let size = old.read(&mut part)?;
            if size == 0 {
                break;
            }
            new.write_all(&part[..size])?;
            now.done += size as u64;
            if !step(now) {
                return Ok(None);
            }
        }
        if let Ok(time) = old.metadata().and_then(|m| m.modified()) {
            let _ = new.set_modified(time);
        }
    }
    Ok(Some(all.len()))
}

/// Add a resource pack or a world that someone dropped on a window. Answers with
/// what to say and which kind it was, or nothing if it is neither.
pub fn take(
    path: &Path,
    game: &Path,
) -> Option<std::result::Result<(String, &'static str), String>> {
    let called = name(path);
    let copied = |found: Found, wanted: Wanted| {
        let done = copy(&found, wanted, game, &mut |_| true);
        let done = done.map_err(|e| format!("{called} could not be added. {e}"))?;
        let whole = done.failed.is_empty();
        whole
            .then_some(())
            .ok_or_else(|| format!("{called} could not be read."))
    };
    let item = || Item {
        name: called.clone(),
        path: path.into(),
        bytes: fs::metadata(path).map_or(0, |m| if m.is_file() { m.len() } else { 0 }),
        files: 1,
    };
    if let Some(format) = pack(path) {
        let mut found = Found::default();
        found.packs.push(item());
        let packs = Wanted {
            packs: true,
            ..Wanted::default()
        };
        let more = match format {
            1 => "",
            _ => " It is made for another version of Minecraft, so some of it may not show.",
        };
        let say = format!("{called} is in your resource packs.{more}");
        return Some(copied(found, packs).map(|()| (say, "packs")));
    }
    if let Some(world) = world(path) {
        if world.newer {
            return Some(Err(format!(
                "{} was made by a newer Minecraft, which 1.8.9 can't open.",
                world.name
            )));
        }
        let mut found = Found::default();
        found.worlds.push(item());
        let worlds = Wanted {
            worlds: true,
            ..Wanted::default()
        };
        let say = format!("{} is in your worlds.", world.name);
        return Some(copied(found, worlds).map(|()| (say, "worlds")));
    }
    let end = path.extension().unwrap_or_default();
    if end.eq_ignore_ascii_case("zip")
        && let Ok(folder) = unpack_world(path, &game.join("saves"))
    {
        let world = world(&folder).unwrap_or_default();
        return Some(Ok((format!("{} is in your worlds.", world.name), "worlds")));
    }
    None
}

/// Remove what an import left behind that was interrupted a day or more ago.
pub fn tidy(game: &Path) {
    for entry in fs::read_dir(game).into_iter().flatten().flatten() {
        let ours = name(&entry.path()).starts_with(STAGE) && folder(&entry.path());
        let age = entry.metadata().and_then(|m| m.modified()).ok();
        let age = age.and_then(|t| t.elapsed().ok()).unwrap_or_default();
        if ours && age > Duration::from_secs(24 * 60 * 60) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Unpack a world backup beside the worlds and return its folder.
pub fn unpack_world(zip: &Path, saves: &Path) -> Result<PathBuf> {
    const DAMAGED: Error = Error::Invalid("This world backup can't be read.");
    let file = fs::File::open(zip)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| DAMAGED)?;
    if zip.len() > FILES {
        return Err(Error::TooLarge);
    }
    let is_world = |n: &str| n.replace('\\', "/").split('/').next_back() == Some("level.dat");
    let mut found = false;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| DAMAGED)?;
        found |= entry.name().is_ok_and(|n| is_world(&n));
    }
    if !found {
        return Err(DAMAGED);
    }
    fs::create_dir_all(saves)?;
    let game = saves.parent().unwrap_or(saves);
    let stage = tempfile::Builder::new()
        .prefix("importing-")
        .tempdir_in(game)?;
    let mut size = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|_| DAMAGED)?;
        let path = entry.enclosed_name().ok_or(DAMAGED)?;
        if entry.is_symlink() {
            continue;
        }
        let to = stage.path().join(path);
        if entry.is_dir() {
            fs::create_dir_all(to)?;
            continue;
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let limit = 32 << 30;
        let mut new = fs::File::create(to)?;
        size += io::copy(&mut (&mut entry).take(limit - size), &mut new)?;
        if size >= limit {
            return Err(Error::TooLarge);
        }
    }
    // Minecraft puts the world's folder in the file, others only what is in it.
    let mut root = stage.path().to_path_buf();
    if !root.join("level.dat").is_file() {
        let all = inside(&root).into_iter().map(|e| e.path());
        let mut all = all.filter(|p| p.join("level.dat").is_file());
        root = all.next().ok_or(DAMAGED)?;
    }
    if world(&root).is_none() {
        return Err(DAMAGED);
    }
    let known = root != stage.path();
    let name = if known {
        name(&root)
    } else {
        "Restored world".into()
    };
    let to = free_name(saves, &name);
    if known {
        fs::rename(root, &to)?;
    } else {
        fs::rename(stage.keep(), &to)?;
    }
    Ok(to)
}

/// When a file changed, in seconds since 1970.
pub fn changed(meta: &fs::Metadata) -> u64 {
    let time = meta.modified().ok();
    let since = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.unwrap_or(Duration::ZERO).as_secs()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn put(path: &Path, text: impl AsRef<[u8]>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn named(kind: u8, name: &str, value: &[u8]) -> Vec<u8> {
        let mut out = vec![kind];
        out.extend((name.len() as u16).to_be_bytes());
        out.extend(name.as_bytes());
        out.extend(value);
        out
    }
    pub fn level_file(name: &str, newer: bool) -> Vec<u8> {
        let mut text = (name.len() as u16).to_be_bytes().to_vec();
        text.extend(name.as_bytes());
        let mut data = named(11, "Odd", &[0, 0, 0, 1, 1, 2, 3, 4]);
        data.extend(named(9, "Empty", &[0, 127, 255, 255, 255]));
        data.extend(named(8, "LevelName", &text));
        data.extend(named(3, "GameType", &1i32.to_be_bytes()));
        data.extend(named(4, "LastPlayed", &1_766_000_000_000i64.to_be_bytes()));
        if newer {
            data.extend(named(3, "DataVersion", &3000i32.to_be_bytes()));
        }
        data.push(0);
        let mut all = vec![10, 0, 0];
        all.extend(named(10, "Data", &data));
        all.push(0);
        let mut zip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        zip.write_all(&all).unwrap();
        zip.finish().unwrap()
    }
    /// A game's folder with one of everything.
    fn game(at: &Path) {
        put(
            &at.join(OPTIONS),
            "fov:0.3\nrenderDistance:10\nlang:de_DE\nkey_key.use:-99\nkey_key.jump:key.keyboard.g\nguiScale:9\nlastServer:secret.example\nmod.thing:1\n",
        );
        put(
            &at.join("saves/Valley/level.dat"),
            level_file("Valley", false),
        );
        put(&at.join("saves/Valley/region/r.0.0.mca"), [7; 3000]);
        put(&at.join("saves/Valley/session.lock"), "x");
        put(&at.join("saves/New/level.dat"), level_file("New", true));
        put(&at.join("saves/Notes/readme.txt"), "not a world");
        for (name, format) in [("Good", 1), ("Later", 8)] {
            let text =
                format!("{{\"pack\":{{\"pack_format\" : {format},\n\"description\":\"a\nb\"}}}}");
            put(
                &at.join("resourcepacks").join(name).join("pack.mcmeta"),
                text,
            );
        }
        put(&at.join("screenshots/a.png"), "picture");
        put(&at.join("mods/bad.jar"), "mod");
        put(&at.join("launcher_accounts.json"), "secret");
    }

    #[test]
    fn everything_that_fits_is_found_and_copied_once() {
        let dir = tempfile::tempdir().unwrap();
        let bases = Bases::at(dir.path());
        assert!(places("minecraft", &bases).is_empty());
        let from = bases.minecraft();
        game(&from);
        let place = places("minecraft", &bases).remove(0);
        let found = look(&place);
        assert_eq!((found.fov, found.chunks, found.other_keys), (82., 10, 1));
        assert_eq!((found.newer_worlds, found.other_packs), (1, 1));
        let names = |l: &[Item]| l.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&found.worlds), ["Valley"]);
        assert_eq!(names(&found.packs), ["Good"]);
        let lines = found.lines(true, true);
        assert!(lines.contains(&("key_key.jump".into(), "34".into())));
        for out in ["lang", "lastServer", "mod.thing", "guiScale"] {
            assert!(lines.iter().all(|l| l.0 != out), "{out}");
        }
        assert!(
            found
                .lines(false, true)
                .iter()
                .all(|l| l.0.starts_with("key_"))
        );

        let to = dir.path().join("play");
        put(&to.join("saves/Valley/level.dat"), "mine");
        let all = Wanted {
            worlds: true,
            packs: true,
            shots: true,
        };
        let mut last = Step::default();
        let mut hear = |s: &Step| {
            assert!(s.done <= s.total);
            last = s.clone();
            true
        };
        let done = copy(&found, all, &to, &mut hear).unwrap();
        assert_eq!((done.files, done.stopped), (4, false));
        assert_eq!(last.kind, "screenshots");
        assert_eq!(
            fs::read(to.join("saves/Valley/level.dat")).unwrap(),
            b"mine"
        );
        assert_eq!(world(&to.join("saves/Valley 2")).unwrap().name, "Valley");
        assert!(!to.join("saves/Valley 2/session.lock").exists());
        assert!(to.join("resourcepacks/Good/pack.mcmeta").exists());
        for out in ["mods", "launcher_accounts.json", STAGE, "options.txt"] {
            assert!(!to.join(out).exists(), "{out}");
        }
        // The same picture doesn't come over twice.
        let shots = Wanted {
            shots: true,
            ..Wanted::default()
        };
        assert_eq!(copy(&found, shots, &to, &mut |_| true).unwrap().files, 0);
        assert_eq!(inside(&to.join("screenshots")).len(), 1);
        // The original is as it was.
        assert!(from.join("saves/Valley/session.lock").exists());
    }

    #[test]
    fn stopping_leaves_no_half_world() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("old");
        game(&from);
        let found = look(&places_in(&from)[0]);
        let to = dir.path().join("play");
        let worlds = Wanted {
            worlds: true,
            ..Wanted::default()
        };
        let done = copy(&found, worlds, &to, &mut |s| s.done == 0).unwrap();
        assert!(done.stopped);
        assert!(inside(&to.join("saves")).is_empty() && !to.join(STAGE).exists());
    }

    #[test]
    fn launchers_with_several_games_list_them() {
        let dir = tempfile::tempdir().unwrap();
        let bases = Bases::at(dir.path());
        let one = bases.data.join("PrismLauncher/instances/a1");
        game(&one.join(".minecraft"));
        put(&one.join("instance.cfg"), "[General]\nname=PvP 1.8\n");
        put(
            &one.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.8.9"}]}"#,
        );
        put(
            &bases.data.join("PrismLauncher/instances/_LAUNCHER_TEMP/x"),
            "",
        );
        let all = places("prism", &bases);
        assert_eq!(all.len(), 1);
        assert_eq!((&*all[0].name, &*all[0].version), ("PvP 1.8", "1.8.9"));
        // Choosing any of these folders finds the same one.
        for at in [
            bases.data.join("PrismLauncher"),
            bases.data.join("PrismLauncher/instances"),
            one.clone(),
            one.join(".minecraft"),
        ] {
            assert_eq!(places_in(&at), all, "{}", at.display());
        }
        game(&bases.data.join("ModrinthApp/profiles/Fabric"));
        assert_eq!(places("modrinth", &bases)[0].name, "Fabric");
        // Lunar plays in Minecraft's folder too, and only counts if it is there.
        game(&bases.minecraft());
        assert!(places("lunar", &bases).is_empty() && places("badlion", &bases).is_empty());
        game(&bases.home.join(".lunarclient/profiles/1.8"));
        assert_eq!(places("lunar", &bases).len(), 2);
        assert!(places("multimc", &bases).is_empty());
        assert!(places_in(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn damaged_worlds_are_left_out() {
        let good = {
            let mut plain = Vec::new();
            let file = level_file("Valley", false);
            GzDecoder::new(&file[..]).read_to_end(&mut plain).unwrap();
            plain
        };
        let world = level(&good).unwrap();
        assert_eq!((world.mode, world.newer), (1, false));
        assert_eq!(world.played, 1_766_000_000_000);
        for cut in 0..good.len() - 2 {
            assert!(level(&good[..cut]).is_none(), "{cut}");
        }
    }

    #[test]
    fn world_backups_come_back_as_new_worlds() {
        let dir = tempfile::tempdir().unwrap();
        let zip = |name: &str, files: &[(&str, &[u8])]| {
            let path = dir.path().join(name);
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for (name, bytes) in files {
                let how = zip::write::SimpleFileOptions::default();
                zip.start_file(*name, how).unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
            path
        };
        let level = level_file("Valley", false);
        let saves = dir.path().join("game/saves");
        put(&saves.join("Valley/level.dat"), "mine");
        let good = zip(
            "a.zip",
            &[("Valley/level.dat", &level), ("Valley/data/x", b"1")],
        );
        let back = unpack_world(&good, &saves).unwrap();
        assert_eq!(back, saves.join("Valley 2"));
        assert!(back.join("data/x").exists());
        let flat = zip("b.zip", &[("level.dat", &level)]);
        assert_eq!(
            unpack_world(&flat, &saves).unwrap(),
            saves.join("Restored world")
        );
        for bad in [
            zip("c.zip", &[("../level.dat", &level)]),
            zip("d.zip", &[("Valley/level.dat", b"no")]),
            zip("e.zip", &[]),
        ] {
            assert!(unpack_world(&bad, &saves).is_err());
        }
        assert_eq!(inside(&saves).len(), 3);
        assert_eq!(inside(&dir.path().join("game")).len(), 1);
    }
}
