//! What the launcher sent out, for the player to see. It stays on this computer, and says
//! only who got something and why.
use crate::{
    flight,
    library::{Result, write_whole},
};
use kestrel_interface::Value;
use kestrel_store::own::now;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE: &str = "connections.json";
const MOST: usize = 200;
const WEEK: u64 = 7 * 86400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Talk {
    when: u64,
    who: String,
    why: String,
}

#[derive(Debug, Default)]
pub struct Talks {
    file: PathBuf,
    /// The latest is last.
    all: Vec<Talk>,
}

impl Talks {
    /// A damaged file only means that there is nothing to tell.
    pub fn open(root: &Path) -> Self {
        let file = root.join(FILE);
        let bytes = fs::read(&file).unwrap_or_default();
        let all = serde_json::from_slice(&bytes).unwrap_or_default();
        Self { file, all }
    }
    pub fn note(&mut self, who: &str, why: &str) -> Result<()> {
        let when = now();
        self.all.retain(|t| when.saturating_sub(t.when) < WEEK);
        self.all.push(Talk {
            when,
            who: who.into(),
            why: why.into(),
        });
        let old = self.all.len().saturating_sub(MOST);
        self.all.drain(..old);
        let bytes = serde_json::to_vec_pretty(&self.all).map_err(|e| e.to_string())?;
        write_whole(&self.file, &bytes)
            .map_err(|e| format!("Could not note what left this computer. {e}"))
    }
    /// Those of today, the latest first.
    pub fn data(&self) -> Value {
        let hour = flight::Moment::now().hour;
        self.today(now(), (hour * 3600.).round() as u64)
    }
    fn today(&self, now: u64, passed: u64) -> Value {
        let midnight = now.saturating_sub(passed);
        let all = self.all.iter().rev().filter(|t| t.when >= midnight);
        all.map(|t| {
            let minutes = (t.when - midnight) / 60;
            let time = format!("{}:{:02}", minutes / 60, minutes % 60);
            Value::map([
                ("time", time.as_str().into()),
                ("who", t.who.as_str().into()),
                ("why", t.why.as_str().into()),
            ])
        })
        .collect()
    }
}

#[test]
fn only_today_shows_and_a_week_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut talks = Talks::open(dir.path());
    let day = 86400;
    let at = |when| Talk {
        when,
        who: "Microsoft".into(),
        why: "To sign you in".into(),
    };
    talks.all = vec![at(now() - 8 * day), at(now() - 2 * day)];
    talks.note("Mojang", "Your name and skin").unwrap();
    let talks = Talks::open(dir.path());
    assert_eq!(talks.all.len(), 2);
    let latest = talks.all[1].when;
    // Five past eight in the morning.
    let Value::List(shown) = talks.today(latest, 8 * 3600 + 300) else {
        panic!("Not a list")
    };
    assert_eq!(shown.len(), 1);
    assert_eq!(&*shown[0].field("time").text(), "8:05");
    assert_eq!(&*shown[0].field("who").text(), "Mojang");
    fs::write(dir.path().join(FILE), "damaged").unwrap();
    assert!(Talks::open(dir.path()).all.is_empty());
}
