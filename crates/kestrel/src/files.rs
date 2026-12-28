//! Worlds and packs as files: deleting, copying and what a world says about itself.
use crate::menus::{KEPT, ONE_DAY, is_below};
use chrono::Local;
use kestrel_store::nbt::Nbt;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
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

pub fn keep_stars(game: &Path, stars: &BTreeSet<String>) {
    let all = json!({"favorites": stars}).to_string();
    if let Err(problem) = kestrel_store::write_whole(&game.join(PLACES), all.as_bytes()) {
        log::warn!("Could not keep the favorites. {problem}");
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
