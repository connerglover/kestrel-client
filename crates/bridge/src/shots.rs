//! The player's screenshots, and the world or server each is from.
use crate::stats::{date, day_number, weekday};
use kestrel_interface::Value;
use kestrel_store::Kept;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const FILE: &str = "screenshots.json";
/// Pictures that show at first, and how many each press adds.
const STEP: usize = 24;

struct Shot {
    file: String,
    stamp: u64,
}
pub struct Shots {
    folder: PathBuf,
    /// The place that each file is from.
    places: Kept<BTreeMap<String, String>>,
    all: Vec<Shot>,
    most: usize,
}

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
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
/// The game names its pictures by date and time.
pub fn when(file: &str, today: [i32; 3]) -> String {
    let Some(at) = date(file) else {
        return String::new();
    };
    let day = day_number(at);
    match day_number(today) - day {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => DAYS[weekday(day) as usize].into(),
        _ => {
            let [year, month, day] = at;
            let month = MONTHS[(month - 1) as usize];
            if year == today[0] {
                format!("{month} {day}")
            } else {
                format!("{month} {day}, {year}")
            }
        }
    }
}

impl Shots {
    pub fn open(home: &Path, game: &Path) -> (Self, Option<String>) {
        let (places, problem) = Kept::open(&home.join(FILE), "The list of your screenshots");
        let shots = Self {
            folder: game.join("screenshots"),
            places,
            all: Vec::new(),
            most: STEP,
        };
        (shots, problem)
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.places.save()
    }
    /// The game just saved a picture.
    pub fn made(&mut self, file: &str, place: &str) {
        self.places.value.insert(file.into(), place.into());
        self.places.changed = true;
    }
    /// Look at the folder again.
    pub fn look(&mut self) {
        let files = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut all: Vec<_> = files
            .filter_map(|f| {
                let file = f.file_name().into_string().ok()?;
                let meta = f.metadata().ok().filter(|m| m.is_file())?;
                let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                let stamp = since.as_millis() as u64;
                file.to_lowercase()
                    .ends_with(".png")
                    .then_some(Shot { file, stamp })
            })
            .collect();
        all.sort_by(|a, b| (b.stamp, &b.file).cmp(&(a.stamp, &a.file)));
        self.all = all;
    }
    pub fn first(&mut self) {
        self.most = STEP;
    }
    pub fn more(&mut self) {
        self.most += STEP;
    }
    /// The file behind a name from a theme, if it is one of the player's screenshots.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        let known = self.all.iter().any(|s| s.file == file);
        known.then(|| self.folder.join(file))
    }
    pub fn gone(&mut self, file: &str) {
        self.all.retain(|s| s.file != file);
        self.places.changed |= self.places.value.remove(file).is_some();
    }
    fn picture(&self, shot: &Shot) -> String {
        format!("{}|{}", self.folder.join(&shot.file).display(), shot.stamp)
    }
    /// Names of the small pictures that show now.
    pub fn pictures(&self) -> Vec<String> {
        let all = self.all.iter().take(self.most);
        all.map(|s| self.picture(s)).collect()
    }
    pub fn data(&self, today: [i32; 3]) -> Value {
        let list = self.all.iter().take(self.most).map(|s| {
            let place = self.places.value.get(&s.file);
            let name = place.map_or("Screenshot", |p| p);
            Value::map([
                ("id", s.file.as_str().into()),
                ("name", name.into()),
                ("day", when(&s.file, today).as_str().into()),
                ("picture", self.picture(s).as_str().into()),
            ])
        });
        let more = self.all.len().saturating_sub(self.most);
        Value::map([("list", list.collect()), ("more", (more as f64).into())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_say_where_and_when_they_are_from() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("game/screenshots");
        fs::create_dir_all(&folder).unwrap();
        for name in [
            "2026-12-22_14.02.11.png",
            "2026-12-20_09.00.00.png",
            "x.txt",
        ] {
            fs::write(folder.join(name), "?").unwrap();
        }
        let (mut s, _) = Shots::open(dir.path(), &dir.path().join("game"));
        s.made("2026-12-22_14.02.11.png", "Valley");
        s.look();
        let today = [2026, 12, 23];
        let list = s.data(today).field("list");
        let mut words: Vec<_> = { list.list().iter() }
            .map(|l| format!("{} {}", l.field("name").text(), l.field("day").text()))
            .collect();
        words.sort();
        assert_eq!(words, ["Screenshot Sunday", "Valley Yesterday"]);
        assert_eq!(when("2025-01-02_1.png", today), "January 2, 2025");
        assert!(s.path("../secret.png").is_none() && s.path("x.txt").is_none());
        s.gone("2026-12-22_14.02.11.png");
        assert_eq!(s.pictures().len(), 1);
    }
}
