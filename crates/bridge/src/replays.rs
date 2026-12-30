//! The player's replays. The game writes and shows them, see Tape.java and Replay.java.
use crate::shots::when;
use kestrel_interface::Value;
use std::{
    fs::{self, File},
    io::{Read, Result},
    path::{Path, PathBuf},
};

const MARK: &[u8] = b"KREPLAY1";
/// More aren't listed. The plugin keeps at most this many.
const MOST: usize = 100;

struct One {
    file: String,
    name: String,
    seconds: u32,
    size: u64,
    /// Moments that the game noted beside it: when in milliseconds, and what.
    marks: Vec<(u32, String)>,
}
pub struct Replays {
    folder: PathBuf,
    all: Vec<One>,
}

/// Minecraft 26.4.1 records into a zip, and notes beside it how many seconds and where.
fn note(path: &Path) -> Option<(String, u32)> {
    let text = fs::read_to_string(format!("{}.about", path.display())).ok()?;
    let (seconds, name) = text.trim().split_once(' ')?;
    Some((name.into(), seconds.parse().ok()?))
}
fn head(path: &Path) -> Result<(String, u32)> {
    if path.extension().is_some_and(|e| e == "mcpr") {
        return note(path).ok_or(std::io::ErrorKind::InvalidData.into());
    }
    let mut file = File::open(path)?;
    let mut head = [0; 14];
    file.read_exact(&mut head)?;
    if !head.starts_with(MARK) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let [.., a, b, c, d, high, low] = head;
    let mut name = vec![0; u16::from_be_bytes([high, low]) as usize];
    file.read_exact(&mut name)?;
    let time = u32::from_be_bytes([a, b, c, d]);
    Ok((String::from_utf8_lossy(&name).into(), time / 1000))
}
/// The kinds of moments with their names for one and for more.
const KINDS: &[(&str, &str, &str)] = &[
    ("death", "death", "deaths"),
    ("won", "win", "wins"),
    ("clip", "clip", "clips"),
];
fn marks(path: &Path) -> Vec<(u32, String)> {
    let text = fs::read_to_string(format!("{}.marks", path.display())).unwrap_or_default();
    let mark = |line: &str| {
        let (at, kind) = line.split_once(' ')?;
        Some((at.parse().ok()?, kind.to_string()))
    };
    text.lines().filter_map(mark).collect()
}
fn about(seconds: u32, size: u64) -> String {
    let long = match seconds {
        0..60 => format!("{seconds} seconds"),
        60..120 => "1 minute".into(),
        _ => format!("{} minutes", seconds / 60),
    };
    format!("{long}, {:.1} MB", size as f64 / 1e6)
}

impl Replays {
    pub fn open(game: &Path) -> Self {
        Self {
            folder: game.join("replays"),
            all: Vec::new(),
        }
    }
    /// Look at the folder again.
    pub fn look(&mut self) {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut all: Vec<_> = files
            .filter_map(|f| {
                let file = f.file_name().into_string().ok()?;
                let ours = file.ends_with(".replay") || file.ends_with(".mcpr");
                ours.then_some(())?;
                let (name, seconds) = head(&f.path()).ok()?;
                Some(One {
                    file,
                    name,
                    seconds,
                    size: f.metadata().ok()?.len(),
                    marks: marks(&f.path()),
                })
            })
            .collect();
        all.sort_by(|a, b| b.file.cmp(&a.file));
        all.truncate(MOST);
        self.all = all;
    }
    /// The file behind a name from a theme, if it is one of the player's replays.
    pub fn path(&self, file: &str) -> std::result::Result<PathBuf, String> {
        let known = self.all.iter().any(|s| s.file == file);
        let known = known.then(|| self.folder.join(file));
        known.ok_or("It is no longer there.".into())
    }
    /// The last moment of a kind in one of the player's replays.
    pub fn moment(&self, file: &str, kind: &str) -> std::result::Result<(u32, String), String> {
        let one = self.all.iter().find(|r| r.file == file);
        let last = one.and_then(|r| r.marks.iter().rev().find(|m| m.1 == kind));
        last.cloned().ok_or("That moment isn't there.".into())
    }
    pub fn gone(&mut self, file: &str) {
        self.all.retain(|s| s.file != file);
    }
    pub fn data(&self, today: [i32; 3]) -> Value {
        let list = self.all.iter().map(|r| {
            let clock = r.file.get(11..16).unwrap_or_default().replace('.', ":");
            let day = format!("{}, {clock}", when(&r.file, today));
            let mut note = about(r.seconds, r.size);
            for (kind, one, more) in KINDS {
                match r.marks.iter().filter(|m| m.1 == *kind).count() {
                    0 => {}
                    1 => note += &format!(", 1 {one}"),
                    n => note += &format!(", {n} {more}"),
                }
            }
            let has = |kind: &str| r.marks.iter().any(|m| m.1 == kind);
            Value::map([
                ("death", has("death").into()),
                ("clip", has("clip").into()),
                ("id", r.file.as_str().into()),
                ("name", r.name.as_str().into()),
                ("day", day.as_str().into()),
                ("note", note.as_str().into()),
            ])
        });
        list.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_say_where_when_and_how_long() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("replays");
        fs::create_dir_all(&folder).unwrap();
        let mut file = [MARK, &125_000u32.to_be_bytes(), &[0, 6]].concat();
        file.extend(b"Valley\0\x05Robin");
        let name = "2026-12-22_14.02.11.replay";
        fs::write(folder.join(name), &file).unwrap();
        let noted = format!("{name}.marks");
        // The last line was cut off.
        fs::write(
            folder.join(&noted),
            "9000 death\n50000 clip\n61000 death\n7",
        )
        .unwrap();
        // Another program's file, and one that was cut off in its first bytes.
        fs::write(folder.join("a.replay"), "something else entirely").unwrap();
        fs::write(folder.join("b.replay"), &file[..9]).unwrap();
        // From 26.4.1, and one that says nothing about itself.
        let newer = folder.join("2026-12-21_09.00.00.mcpr");
        fs::write(&newer, "PK").unwrap();
        fs::write(format!("{}.about", newer.display()), "75 The Hub\n").unwrap();
        fs::write(folder.join("2026-12-20_09.00.00.mcpr"), "PK").unwrap();
        let mut r = Replays::open(dir.path());
        r.look();
        let list = r.data([2026, 12, 23]);
        assert_eq!(list.list().len(), 2);
        assert_eq!(&*list.list()[1].field("name").text(), "The Hub");
        let word = |n: &str| list.list()[0].field(n).text().to_string();
        assert_eq!(word("name"), "Valley");
        assert_eq!(word("day"), "Yesterday, 14:02");
        assert_eq!(word("note"), "2 minutes, 0.0 MB, 2 deaths, 1 clip");
        assert_eq!(r.moment(name, "death"), Ok((61000, "death".into())));
        assert!(r.moment(name, "won").is_err() && r.moment("a.replay", "death").is_err());
        assert!(r.path("../secret.replay").is_err() && r.path("a.replay").is_err());
        assert!(r.path(name).is_ok());
    }
}
