//! Worlds and packs as files: deleting, copying and what a world says about itself.
use crate::menus::{KEPT, ONE_DAY, is_below};
use chrono::Local;
use kestrel_store::nbt::Nbt;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const PLACES: &str = "kestrel-places.json";
pub const TRASH: &str = "deleted worlds";
/// In a deleted world: when that was, in milliseconds.
const MARK: &str = "kestrel-deleted.txt";
/// A world's own file is never near this.
const LIMIT: u64 = 16 << 20;

type Done<T> = Result<T, String>;
fn words(problem: impl ToString) -> String {
    problem.to_string()
}

/// What `level.dat` says.
#[derive(Debug, Default, PartialEq)]
pub struct Level {
    pub name: String,
    pub ticks: i64,
    pub difficulty: usize,
    /// Where the name is in the file: its first byte and its length.
    at: (usize, usize),
}
fn unpacked(world: &Path) -> Done<Vec<u8>> {
    let file = fs::File::open(world.join("level.dat")).map_err(words)?;
    let mut all = Vec::new();
    let mut from = flate2::read::GzDecoder::new(file).take(LIMIT);
    from.read_to_end(&mut all).map_err(words)?;
    Ok(all)
}
impl Level {
    /// Nothing is known about a world that can't be read.
    pub fn read(world: &Path) -> Self {
        let all = unpacked(world).unwrap_or_default();
        Self::parse(&all).unwrap_or_default()
    }
    fn parse(all: &[u8]) -> Option<Self> {
        let mut level = Self::default();
        let mut nbt = Nbt(all);
        nbt.next()??;
        while let Some((kind, name)) = nbt.next()? {
            if (kind, name) != (10, b"Data") {
                nbt.skip(kind, 0)?;
                continue;
            }
            while let Some((kind, name)) = nbt.next()? {
                match (kind, name) {
                    (8, b"LevelName") => {
                        let text = nbt.text()?;
                        level.at = (all.len() - nbt.0.len() - text.len(), text.len());
                        level.name = String::from_utf8_lossy(text).into_owned();
                    }
                    (4, b"Time") => level.ticks = nbt.number(8)?,
                    (10, b"difficulty_settings") => {
                        while let Some((kind, name)) = nbt.next()? {
                            if (kind, name) == (8, b"difficulty") {
                                let known: [&[u8]; 4] = [b"peaceful", b"easy", b"normal", b"hard"];
                                let word = nbt.text()?;
                                level.difficulty = known.iter().position(|k| *k == word)?;
                            } else {
                                nbt.skip(kind, 0)?;
                            }
                        }
                    }
                    _ => nbt.skip(kind, 0)?,
                }
            }
        }
        Some(level)
    }
}
fn name(world: &Path) -> String {
    let name = Level::read(world).name;
    if name.is_empty() {
        let folder = world.file_name().unwrap_or_default();
        return folder.to_string_lossy().into_owned();
    }
    name
}
/// Write another name into a world and leave everything else as it is.
pub fn rename(world: &Path, to: &str) -> Done<()> {
    let mut all = unpacked(world)?;
    let level = Level::parse(&all).filter(|l| l.at.0 > 2);
    let (at, long) = level.ok_or("The world has no name to change.")?.at;
    // Java writes letters beyond its own first plane in another way, so those are left out.
    let to: String = to
        .chars()
        .filter(|c| *c != '\0' && *c <= '\u{ffff}')
        .collect();
    let to = &to[..to.floor_char_boundary(256)];
    let count = (to.len() as u16).to_be_bytes();
    all.splice(at - 2..at + long, count.into_iter().chain(to.bytes()));
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    out.write_all(&all).map_err(words)?;
    let whole = out.finish().map_err(words)?;
    kestrel_store::write_whole(&world.join("level.dat"), &whole).map_err(words)
}

/// A folder name that no world uses yet.
pub fn free(folder: &Path, name: &str) -> String {
    let fits = |c: char| c.is_alphanumeric() || " ()_-".contains(c);
    let clean = name.trim().chars().map(|c| if fits(c) { c } else { '_' });
    let mut clean = clean.collect::<String>().trim().to_string();
    let lower = clean.to_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&&*lower) || { ["com", "lpt"].iter() }
        .filter_map(|d| lower.strip_prefix(d))
        .any(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    if clean.is_empty() || device {
        clean.insert_str(0, "World");
    }
    let numbered = (2..).map(|n| format!("{clean} ({n})"));
    let mut all = std::iter::once(clean.clone()).chain(numbered);
    all.find(|n| !folder.join(n).exists()).unwrap_or(clean)
}
/// Only ever a world right inside the folder.
fn inside(folder: &Path, id: &str) -> Done<PathBuf> {
    if is_below(folder, id) {
        Ok(folder.join(id))
    } else {
        Err(format!("There is no world called {id}."))
    }
}

/// Put a world aside. Answers its new folder and its name.
pub fn delete(game: &Path, id: &str) -> Done<(String, String)> {
    let world = inside(&game.join("saves"), id)?;
    let name = name(&world);
    let trash = game.join(TRASH);
    fs::create_dir_all(&trash).map_err(words)?;
    let to = free(&trash, id);
    fs::rename(&world, trash.join(&to)).map_err(words)?;
    mark(&trash.join(&to));
    Ok((to, name))
}
fn mark(world: &Path) {
    let now = Local::now().timestamp_millis().to_string();
    if let Err(problem) = fs::write(world.join(MARK), now) {
        log::warn!(
            "Could not write when {} was deleted. {problem}",
            world.display()
        );
    }
}
pub fn restore(game: &Path, id: &str) -> Done<String> {
    let world = inside(&game.join(TRASH), id)?;
    let name = name(&world);
    let saves = game.join("saves");
    let to = saves.join(free(&saves, id));
    fs::rename(&world, &to).map_err(words)?;
    let _ = fs::remove_file(to.join(MARK));
    Ok(name)
}
pub fn erase(game: &Path, id: &str) -> Done<String> {
    let world = inside(&game.join(TRASH), id)?;
    let name = name(&world);
    fs::remove_dir_all(&world).map_err(words)?;
    Ok(format!("{name} is gone for good."))
}
/// Deleted worlds with their names and how many days they stay. Those that are due go now.
pub fn trash(game: &Path) -> Vec<(String, String, i64)> {
    let folder = game.join(TRASH);
    let all = fs::read_dir(&folder).into_iter().flatten().flatten();
    let all = all.filter(|w| w.path().join("level.dat").is_file());
    let mut list = Vec::new();
    for world in all {
        let path = world.path();
        let when = fs::read_to_string(path.join(MARK)).ok();
        let when = when.and_then(|w| w.trim().parse::<i64>().ok());
        let now = Local::now().timestamp_millis();
        let left = match when.filter(|w| *w <= now) {
            Some(when) => (when + KEPT - now + ONE_DAY - 1).div_euclid(ONE_DAY),
            None => {
                mark(&path);
                KEPT / ONE_DAY
            }
        };
        let id = world.file_name().to_string_lossy().into_owned();
        if left <= 0 {
            let game = game.to_path_buf();
            std::thread::spawn(move || erase(&game, &id));
        } else {
            list.push((id, name(&path), left));
        }
    }
    list
}

/// Every file below a folder, with its place in there. Links are left out.
fn each(folder: &Path, work: &mut dyn FnMut(&Path, &Path) -> Done<()>) -> Done<()> {
    fn step(top: &Path, at: &Path, work: &mut dyn FnMut(&Path, &Path) -> Done<()>) -> Done<()> {
        for one in fs::read_dir(at).map_err(words)? {
            let one = one.map_err(words)?;
            let (kind, path) = (one.file_type().map_err(words)?, one.path());
            if kind.is_dir() {
                step(top, &path, work)?;
            } else if kind.is_file() && one.file_name() != "session.lock" {
                work(&path, path.strip_prefix(top).map_err(words)?)?;
            }
        }
        Ok(())
    }
    step(folder, folder, work)
}
pub fn copy(saves: &Path, id: &str) -> Done<String> {
    let world = inside(saves, id)?;
    let title = format!("{} copy", name(&world));
    let to = saves.join(free(saves, &title));
    each(&world, &mut |from, place| {
        let to = to.join(place);
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder).map_err(words)?;
        }
        fs::copy(from, to).map(|_| ()).map_err(words)
    })?;
    rename(&to, &title)?;
    Ok(format!("Made {title}."))
}
pub fn backup(game: &Path, id: &str) -> Done<String> {
    let world = inside(&game.join("saves"), id)?;
    let folder = game.join("backups");
    fs::create_dir_all(&folder).map_err(words)?;
    let file = format!("{id} {}", Local::now().format("%Y-%m-%d %H-%M-%S"));
    let part = folder.join(format!("{file}.part"));
    let mut to = zip::ZipWriter::new(fs::File::create(&part).map_err(words)?);
    let how = zip::write::SimpleFileOptions::default().large_file(true);
    each(&world, &mut |from, place| {
        let place = place.to_string_lossy().replace('\\', "/");
        to.start_file(format!("{id}/{place}"), how).map_err(words)?;
        let mut from = fs::File::open(from).map_err(words)?;
        std::io::copy(&mut from, &mut to).map(|_| ()).map_err(words)
    })?;
    to.finish().map_err(words)?;
    fs::rename(&part, folder.join(format!("{file}.zip"))).map_err(words)?;
    Ok(format!("Backed up {} to the backups folder.", name(&world)))
}

/// Seconds on each server, by its id. Worlds have that in the game's statistics.
pub type Played = BTreeMap<String, f64>;
pub fn read_places(game: &Path) -> (BTreeSet<String>, Played) {
    let all = fs::read(game.join(PLACES)).ok();
    let all = all.and_then(|s| serde_json::from_slice::<Value>(&s).ok());
    let all = all.unwrap_or_default();
    let stars = all["favorites"].as_array().into_iter().flatten();
    let played = all["played"].as_object().into_iter().flatten();
    (
        stars.filter_map(|s| Some(s.as_str()?.into())).collect(),
        played.filter_map(|(id, s)| Some((id.clone(), s.as_f64()?))).collect(),
    )
}
pub fn keep_places(game: &Path, stars: &BTreeSet<String>, played: &Played) {
    let all = json!({"favorites": stars, "played": played}).to_string();
    if let Err(problem) = kestrel_store::write_whole(&game.join(PLACES), all.as_bytes()) {
        log::warn!("Could not keep the favorites. {problem}");
    }
}
/// What a world's other files say: its seed, the kind of its land and the time played there.
#[derive(Default)]
pub struct More {
    pub seed: String,
    pub kind: &'static str,
    pub seconds: f64,
}
pub fn more(world: &Path) -> More {
    let file = fs::File::open(world.join("data/minecraft/world_gen_settings.dat"));
    let mut all = Vec::new();
    if let Ok(file) = file {
        let _ = flate2::read::GzDecoder::new(file).take(LIMIT).read_to_end(&mut all);
    }
    let find = |what: &[u8]| all.windows(what.len()).position(|w| w == what);
    let mark = b"\x04\0\x04seed";
    let seed = find(mark).and_then(|at| all.get(at + mark.len()..)?.first_chunk());
    let kinds: [(&[u8], &str); 3] = [
        (b"minecraft:flat", "flat"),
        (b"minecraft:large_biomes", "largeBiomes"),
        (b"minecraft:amplified", "amplified"),
    ];
    let stats = fs::read_dir(world.join("players/stats"));
    let ticks = stats.into_iter().flatten().flatten().filter_map(|s| {
        let all: Value = serde_json::from_slice(&fs::read(s.path()).ok()?).ok()?;
        all["stats"]["minecraft:custom"]["minecraft:play_time"].as_f64()
    });
    More {
        seed: seed.map_or(String::new(), |s| i64::from_be_bytes(*s).to_string()),
        kind: { kinds.iter() }
            .find(|k| find(k.0).is_some())
            .map_or(if all.is_empty() { "" } else { "default" }, |k| k.1),
        // The most anyone played, which is the owner in a world of one's own.
        seconds: ticks.fold(0., f64::max) / 20.,
    }
}
/// How large everything in a folder is.
pub fn measure(folder: &Path) -> u64 {
    let mut all = 0;
    let _ = each(folder, &mut |file, _| {
        all += fs::metadata(file).map_or(0, |m| m.len());
        Ok(())
    });
    all
}
/// Keep a small picture as a file that looks can read.
pub fn small_picture(game: &Path, name: &str, png: &[u8]) -> Option<PathBuf> {
    let mut from = image::ImageReader::with_format(io::Cursor::new(png), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(1024), Some(1024));
    from.limits(limits);
    let image = from.decode().ok()?.thumbnail_exact(64, 64);
    let folder = game.join("kestrel pictures");
    fs::create_dir_all(&folder).ok()?;
    let mut hash = std::hash::DefaultHasher::new();
    (name, png).hash(&mut hash);
    let file = folder.join(format!("{:016x}.png", hash.finish()));
    if !file.is_file() {
        image.save(&file).ok()?;
    }
    Some(file)
}
/// What a pack says about itself, its picture, and whether it was made for another Minecraft.
pub fn pack(game: &Path, id: &str, format: i64) -> (String, Option<PathBuf>, bool) {
    let path = { game.join("resourcepacks") }.join(id.strip_prefix("file/").unwrap_or(id));
    let read = |name: &str| -> Option<Vec<u8>> {
        let mut all = Vec::new();
        if path.is_dir() {
            fs::File::open(path.join(name)).ok()?.take(LIMIT).read_to_end(&mut all).ok()?;
        } else {
            let mut zip = zip::ZipArchive::new(fs::File::open(&path).ok()?).ok()?;
            zip.by_name(name).ok()?.take(LIMIT).read_to_end(&mut all).ok()?;
        }
        Some(all)
    };
    let about = read("pack.mcmeta").unwrap_or_default();
    let about = about.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&about);
    let about: Value = serde_json::from_slice(about).unwrap_or_default();
    let about = &about["pack"];
    let major = |v: &Value| v.as_i64().or_else(|| v.get(0)?.as_i64());
    let range = &about["supported_formats"];
    let usual = major(&about["pack_format"]);
    let low = { major(&about["min_format"]).or_else(|| major(&range["min_inclusive"])) }
        .or_else(|| major(range))
        .or(usual);
    let high = { major(&about["max_format"]).or_else(|| major(&range["max_inclusive"])) }
        .or_else(|| range.get(1)?.as_i64())
        .or(low);
    let fits = low.zip(high).is_some_and(|(l, h)| (l..=h).contains(&format));
    let mut note = String::new();
    plain(&about["description"], &mut note);
    let picture = read("pack.png").and_then(|p| small_picture(game, id, &p));
    (note.replace('\n', " ").trim().into(), picture, !fits)
}
/// Words of a text the way Minecraft writes them, without colors.
fn plain(text: &Value, to: &mut String) {
    match text {
        Value::String(s) => {
            let mut letters = s.chars();
            while let Some(c) = letters.next() {
                if c == '\u{a7}' {
                    letters.next();
                } else {
                    to.push(c);
                }
            }
        }
        Value::Array(all) => all.iter().for_each(|t| plain(t, to)),
        Value::Object(o) => {
            let word = ["text", "fallback", "translate"].iter().find_map(|k| o.get(*k));
            word.into_iter().chain(o.get("extra")).for_each(|t| plain(t, to));
        }
        _ => {}
    }
}
/// The packs in the game's folder, as its options name them.
pub fn packs(game: &Path) -> Vec<String> {
    let all = fs::read_dir(game.join("resourcepacks"));
    let all = all.into_iter().flatten().flatten().filter(|p| {
        let path = p.path();
        path.join("pack.mcmeta").is_file() || path.extension().is_some_and(|e| e == "zip")
    });
    let mut all: Vec<_> = all
        .map(|p| format!("file/{}", p.file_name().to_string_lossy()))
        .collect();
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `level.dat` with a name, some time and a difficulty, and something behind them.
    fn world(at: &Path, name: &str) {
        fs::create_dir_all(at.join("region")).unwrap();
        fs::write(at.join("region/r.0.0.mca"), b"blocks").unwrap();
        fs::write(at.join("session.lock"), b"x").unwrap();
        let mut all = b"\x0a\0\0\x0a\0\x04Data\x04\0\x04Time".to_vec();
        all.extend(48_000i64.to_be_bytes());
        all.extend(b"\x08\0\x09LevelName");
        all.extend((name.len() as u16).to_be_bytes());
        all.extend(name.bytes());
        all.extend(b"\x0a\0\x13difficulty_settings\x08\0\x0adifficulty\0\x04hard\0");
        all.extend(b"\x01\0\x01z\x07\0\0");
        let mut out = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        out.write_all(&all).unwrap();
        fs::write(at.join("level.dat"), out.finish().unwrap()).unwrap();
    }

    #[test]
    fn worlds_are_renamed_copied_backed_up_deleted_and_restored() {
        let game = tempfile::tempdir().unwrap();
        let game = game.path();
        let saves = game.join("saves");
        world(&saves.join("Home"), "Home");
        let level = Level::read(&saves.join("Home"));
        assert_eq!(
            (&*level.name, level.ticks, level.difficulty),
            ("Home", 48_000, 3)
        );

        rename(&saves.join("Home"), "A much longer näme").unwrap();
        let after = Level::read(&saves.join("Home"));
        assert_eq!((&*after.name, after.difficulty), ("A much longer näme", 3));
        let tail = unpacked(&saves.join("Home")).unwrap();
        assert!(tail.ends_with(b"\x01\0\x01z\x07\0\0"));

        copy(&saves, "Home").unwrap();
        let copied = saves.join("A much longer näme copy");
        assert_eq!(Level::read(&copied).name, "A much longer näme copy");
        assert_eq!(
            fs::read(copied.join("region/r.0.0.mca")).unwrap(),
            b"blocks"
        );
        assert!(!copied.join("session.lock").exists());

        backup(game, "Home").unwrap();
        let zip = fs::read_dir(game.join("backups")).unwrap().next().unwrap();
        let zip = fs::File::open(zip.unwrap().path()).unwrap();
        let zip = zip::ZipArchive::new(zip).unwrap();
        assert!(
            zip.file_names()
                .any(|n| n.unwrap() == "Home/region/r.0.0.mca")
        );

        let (id, _) = delete(game, "Home").unwrap();
        assert!(!saves.join("Home").exists());
        assert_eq!(trash(game), [(id.clone(), after.name.clone(), 30)]);
        restore(game, &id).unwrap();
        assert!(saves.join("Home/region/r.0.0.mca").is_file());
        assert!(!saves.join("Home").join(MARK).exists());
        for bad in ["", "..", ".", "../saves", "C:/", "nothing"] {
            assert!(delete(game, bad).is_err(), "{bad}");
        }
        assert!(saves.is_dir());
    }

    #[test]
    fn packs_say_what_they_are_and_places_stay() {
        let game = tempfile::tempdir().unwrap();
        let game = game.path();
        let packs = game.join("resourcepacks");
        for (name, about, note, warn) in [
            ("Old", r#"{"pack":{"pack_format":1,"description":"\u00a7aFor\n1.8"}}"#, "For 1.8", true),
            (
                "New",
                r#"{"pack":{"min_format":[80,0],"max_format":110,"description":["a",{"text":"b","extra":["c"]}]}}"#,
                "abc",
                false,
            ),
            ("Wide", r#"{"pack":{"pack_format":9,"supported_formats":[9,104]}}"#, "", false),
            ("Bad", "{", "", true),
        ] {
            fs::create_dir_all(packs.join(name)).unwrap();
            fs::write(packs.join(name).join("pack.mcmeta"), about).unwrap();
            let is = pack(game, &format!("file/{name}"), 104);
            assert_eq!(is, (note.into(), None, warn), "{name}");
        }
        let stars = BTreeSet::from(["world:A".to_string()]);
        let played = Played::from([("server:b".to_string(), 90.)]);
        keep_places(game, &stars, &played);
        assert_eq!(read_places(game), (stars, played));
    }

    #[test]
    fn folder_names_are_free_and_allowed() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(free(folder.path(), " a/b: c "), "a_b_ c");
        assert_eq!(free(folder.path(), "con"), "Worldcon");
        assert_eq!(free(folder.path(), "Com1"), "WorldCom1");
        assert_eq!(free(folder.path(), ""), "World");
        fs::create_dir(folder.path().join("World")).unwrap();
        assert_eq!(free(folder.path(), ""), "World (2)");
    }
}
