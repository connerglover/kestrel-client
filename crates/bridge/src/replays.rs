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
}
pub struct Replays {
    folder: PathBuf,
    all: Vec<One>,
}

fn head(path: &Path) -> Result<(String, u32)> {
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
                file.ends_with(".replay").then_some(())?;
                let (name, seconds) = head(&f.path()).ok()?;
                Some(One {
                    file,
                    name,
                    seconds,
                    size: f.metadata().ok()?.len(),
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
    pub fn gone(&mut self, file: &str) {
        self.all.retain(|s| s.file != file);
    }
    pub fn data(&self, today: [i32; 3]) -> Value {
        let list = self.all.iter().map(|r| {
            let clock = r.file.get(11..16).unwrap_or_default().replace('.', ":");
            let day = format!("{}, {clock}", when(&r.file, today));
            Value::map([
                ("id", r.file.as_str().into()),
                ("name", r.name.as_str().into()),
                ("day", day.as_str().into()),
                ("note", about(r.seconds, r.size).as_str().into()),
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
        // Another program's file, and one that was cut off in its first bytes.
        fs::write(folder.join("a.replay"), "something else entirely").unwrap();
        fs::write(folder.join("b.replay"), &file[..9]).unwrap();
        let mut r = Replays::open(dir.path());
        r.look();
        let list = r.data([2026, 12, 23]);
        assert_eq!(list.list().len(), 1);
        let word = |n: &str| list.list()[0].field(n).text().to_string();
        assert_eq!(word("name"), "Valley");
        assert_eq!(word("day"), "Yesterday, 14:02");
        assert_eq!(word("note"), "2 minutes, 0.0 MB");
        assert!(r.path("../secret.replay").is_err() && r.path("a.replay").is_err());
        assert!(r.path(name).is_ok());
    }
}
