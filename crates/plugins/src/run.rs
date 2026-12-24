//! Runs every plugin that is on, away from the thread that draws the game.
use crate::{
    About, Choices, Guest,
    live::{Game, SETTINGS},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

/// One line of what a plugin shows. The theme decides how it looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Text {
        label: String,
        value: String,
        /// Its color, unless the theme decides.
        tint: Option<u32>,
    },
    Key {
        name: String,
        down: bool,
        /// What it says below its name.
        note: String,
    },
    Item {
        id: i32,
        kind: i32,
        left: f32,
        value: String,
    },
    Effect {
        id: i32,
        name: String,
        value: String,
        tint: Option<u32>,
    },
    /// A place in a grid. `id` is 0 when it is empty.
    Slot { id: i32, kind: i32, count: i32 },
    /// Something on a line, from 0 to 1.
    Mark { at: f32, kind: String, name: String },
    /// Bars from 0 to 1, and whether each stands out.
    Bars(Vec<(f32, bool)>),
}
/// A plugin's latest answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub rows: Vec<Row>,
    pub changes: BTreeMap<&'static str, f32>,
}

/// Updates in a second, for plugins that follow the controls and for the others.
const QUICK: u32 = 120;
const CALM: u32 = 20;

#[derive(Clone, Copy)]
struct Asked {
    settings: [f32; SETTINGS],
    /// The keys that belong to its settings, in the same places.
    keys: [i32; SETTINGS],
}
struct Work {
    guest: Guest,
    asked: Asked,
    next: Instant,
}
#[derive(Default)]
struct Desk {
    game: Option<(Game, Arc<[i32]>)>,
    /// Plugins to run from now on. One without a guest is running already.
    list: Option<Vec<(String, Option<Guest>, Asked)>>,
    shown: BTreeMap<String, Shown>,
    problems: Vec<String>,
    fresh: bool,
    closed: bool,
}
/// Dropping it ends its thread after the update that is running.
pub struct Plugins {
    all: Vec<(About, Vec<u8>)>,
    desk: Arc<(Mutex<Desk>, Condvar)>,
    /// Keys the game should watch, each once.
    watched: Arc<[i32]>,
    /// Plugins that were started and not turned off since.
    running: BTreeSet<String>,
    shown: BTreeMap<String, Shown>,
}

fn work(desk: &(Mutex<Desk>, Condvar)) {
    let (lock, bell) = desk;
    let mut list = Vec::<Work>::new();
    loop {
        let (game, held) = {
            let Ok(mut d) = lock.lock() else { return };
            loop {
                if d.closed {
                    return;
                }
                if let Some(new) = d.list.take() {
                    let mut before = std::mem::take(&mut list);
                    for (id, guest, asked) in new {
                        let same = before.iter().position(|w| w.guest.about.id == id);
                        let same = same.map(|i| before.swap_remove(i).guest);
                        if let Some(guest) = guest.or(same) {
                            let next = Instant::now();
                            list.push(Work { guest, asked, next });
                        }
                    }
                    d.shown
                        .retain(|id, _| list.iter().any(|w| w.guest.about.id == *id));
                    d.fresh = true;
                }
                if let Some(game) = d.game.take() {
                    break game;
                }
                d = match bell.wait(d) {
                    Ok(d) => d,
                    Err(_) => return,
                };
            }
        };
        let mut answers = Vec::new();
        let now = Instant::now();
        list.retain_mut(|w| {
            if now < w.next {
                return true;
            }
            let about = &w.guest.about;
            let keys = about.quick
                || w.asked.keys.iter().any(|k| *k != 0)
                || about.reads.iter().any(|r| r == "keys");
            w.next = now + Duration::from_secs(1) / if keys { QUICK } else { CALM };
            let mut game = game;
            game.settings = w.asked.settings;
            for (place, key) in w.asked.keys.iter().enumerate() {
                game.held[place] = u8::from(*key != 0 && held.contains(key));
            }
            let answer = w.guest.update(&game);
            let fine = answer.is_ok();
            answers.push((w.guest.about.id.clone(), w.guest.about.name.clone(), answer));
            fine
        });
        let Ok(mut d) = lock.lock() else { return };
        if d.list.is_some() {
            // These answers belong to plugins or settings that changed meanwhile.
            continue;
        }
        for (id, name, answer) in answers {
            match answer {
                Ok(shown) => {
                    if d.shown.get(&id) != Some(&shown) {
                        d.shown.insert(id, shown);
                        d.fresh = true;
                    }
                }
                Err(e) => {
                    d.shown.remove(&id);
                    d.fresh = true;
                    d.problems.push(format!("{name} was turned off. {e}"));
                }
            }
        }
    }
}

impl Plugins {
    pub fn new(all: Vec<(About, Vec<u8>)>) -> crate::Result<Self> {
        let desk = Arc::<(Mutex<Desk>, Condvar)>::default();
        let own = desk.clone();
        thread::Builder::new()
            .name("kestrel-plugins".into())
            .spawn(move || work(&own))
            .map_err(|e| format!("Plugins can't run. {e}"))?;
        Ok(Self {
            all,
            desk,
            watched: Arc::new([]),
            running: BTreeSet::new(),
            shown: BTreeMap::new(),
        })
    }
    pub fn all(&self) -> impl Iterator<Item = &About> {
        self.all.iter().map(|a| &a.0)
    }
    pub fn find(&self, id: &str) -> Option<&About> {
        self.all().find(|a| a.id == id)
    }
    /// Follow these choices. Plugins that stay on keep what they were counting.
    pub fn choose(&mut self, choices: &Choices) -> Vec<String> {
        let (mut list, mut problems, mut watched) = (Vec::new(), Vec::new(), Vec::new());
        for (about, bytes) in self.all.iter().filter(|a| choices.on(&a.0)) {
            let running = self.running.contains(&about.id);
            let guest = match (!running)
                .then(|| Guest::new(about.clone(), bytes))
                .transpose()
            {
                Ok(guest) => guest,
                Err(e) => {
                    problems.push(format!("{} didn't start. {e}", about.name));
                    continue;
                }
            };
            let (mut settings, mut keys) = ([0.; SETTINGS], [0; SETTINGS]);
            // The look comes after a plugin's own settings and is only for the theme.
            let numbers = choices.numbers(about).into_iter();
            for (i, n) in numbers.take(SETTINGS).enumerate() {
                settings[i] = n;
                if about.settings[i].kind == crate::Kind::Key {
                    keys[i] = n as i32;
                }
            }
            watched.extend(keys.iter().filter(|k| **k != 0));
            list.push((about.id.clone(), guest, Asked { settings, keys }));
        }
        watched.sort_unstable();
        watched.dedup();
        self.watched = watched.into();
        self.running = list.iter().map(|l| l.0.clone()).collect();
        if let Ok(mut d) = self.desk.0.lock() {
            // A guest the thread hasn't picked up yet must not get lost.
            for (id, guest, _) in d.list.take().into_iter().flatten() {
                if let Some(new) = list.iter_mut().find(|l| l.0 == id && l.1.is_none()) {
                    new.1 = guest;
                }
            }
            d.list = Some(list);
        }
        self.desk.1.notify_one();
        problems
    }
    pub fn watched(&self) -> &[i32] {
        &self.watched
    }
    /// Show the plugins the game as it is now. `held` has the watched keys that
    /// are down. A plugin that is still busy skips to the newest one later.
    pub fn submit(&self, game: Game, held: &[i32]) {
        if let Ok(mut d) = self.desk.0.lock() {
            d.game = Some((game, held.into()));
        }
        self.desk.1.notify_one();
    }
    /// What each plugin shows now, and whether that changed since the last call.
    pub fn shown(&mut self) -> (&BTreeMap<String, Shown>, bool) {
        let mut fresh = false;
        if let Ok(mut d) = self.desk.0.lock() {
            fresh = std::mem::take(&mut d.fresh);
            if fresh {
                self.shown = d.shown.clone();
            }
        }
        (&self.shown, fresh)
    }
    /// Everything the plugins want changed.
    pub fn changes(&self) -> BTreeMap<&'static str, f32> {
        let all = self.shown.values();
        all.flat_map(|s| s.changes.iter().map(|(k, v)| (*k, *v)))
            .collect()
    }
    pub fn problems(&self) -> Vec<String> {
        let desk = self.desk.0.lock();
        desk.map(|mut d| std::mem::take(&mut d.problems))
            .unwrap_or_default()
    }
}
impl Drop for Plugins {
    fn drop(&mut self) {
        if let Ok(mut d) = self.desk.0.lock() {
            d.closed = true;
        }
        self.desk.1.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A plugin that counts its updates, or does something worse.
    fn module(about: &str, update: &str) -> (About, Vec<u8>) {
        let about = about.replace('"', "\\22");
        let text = format!(
            r#"(module (memory (export "memory") 1 4)
              (@custom "kestrel" "{about}")
              (data (i32.const 9000) "row\tA\t0\nset\tzoom\t99\nset\tbright\t1\n")
              (func (export "kestrel_input_v2") (result i32) i32.const 0)
              (func (export "kestrel_update_v2") (param i32) (result i64) {update}))"#
        );
        let bytes = wat::parse_str(text).unwrap();
        (About::read(&bytes).unwrap(), bytes)
    }
    // Text at 9000, 33 bytes long, whose digit goes up to 9.
    const COUNT: &str = "(i32.store8 (i32.const 9006) (i32.add (i32.load8_u (i32.const 9006)) (i32.lt_u (i32.load8_u (i32.const 9006)) (i32.const 57)))) (i64.const 38654705664033)";
    const ABOUT: &str = r#"{"id":"probe","name":"Probe","note":"A test","group":"Tests","changes":["zoom"],"settings":[{"id":"far","label":"Far","kind":"slider","default":2.0,"min":1,"max":5,"step":0.5},{"id":"key","label":"Key","kind":"key","default":46}]}"#;

    fn wait(plugins: &mut Plugins, mut test: impl FnMut(&BTreeMap<String, Shown>) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            plugins.submit(Game::default(), &[]);
            if test(plugins.shown().0) {
                return;
            }
            assert!(
                Instant::now() < end,
                "The plugins did not get there in time."
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn answers_are_limited_to_what_the_description_asks_for() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("plugins.json");
        let (mut choices, _) = Choices::open(&file, 1);
        let mut plugins = Plugins::new(vec![module(ABOUT, COUNT)]).unwrap();
        assert!(plugins.choose(&choices).is_empty() && plugins.watched().is_empty());
        choices.switch("probe", true).unwrap();
        assert!(plugins.choose(&choices).is_empty());
        assert_eq!(plugins.watched(), [46]);
        wait(&mut plugins, |s| s.contains_key("probe"));
        // It asked for too much zoom, and for brightness without saying so.
        assert_eq!(plugins.changes(), BTreeMap::from([("zoom", 50.)]));

        let count = |s: &BTreeMap<String, Shown>| match s.get("probe")?.rows.first()? {
            Row::Text { value, .. } => value.parse::<i32>().ok(),
            _ => None,
        };
        wait(&mut plugins, |s| count(s) >= Some(3));
        let about = plugins.find("probe").unwrap().clone();
        choices.set(&about, "far", &json!(3.2)).unwrap();
        assert_eq!(choices.value(&about, "far"), json!(3.0));
        plugins.choose(&choices);
        plugins.submit(Game::default(), &[]);
        assert!(count(plugins.shown().0) >= Some(3), "It keeps counting.");
        choices.switch("probe", false).unwrap();
        plugins.choose(&choices);
        wait(&mut plugins, |s| s.is_empty());
    }

    #[test]
    fn a_plugin_that_never_ends_is_turned_off() {
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        choices.switch("probe", true).unwrap();
        let mut plugins = Plugins::new(vec![module(ABOUT, "(loop br 0) unreachable")]).unwrap();
        plugins.choose(&choices);
        let mut problems = Vec::new();
        for _ in 0..500 {
            plugins.submit(Game::default(), &[]);
            problems.extend(plugins.problems());
            if !problems.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(problems, ["Probe was turned off. It took too long."]);
    }

    #[test]
    fn choices_are_shared_and_belong_to_a_profile() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("plugins.json");
        let (mut game, _) = Choices::open(&file, 1);
        let (mut launcher, _) = Choices::open(&file, 1);
        let (about, _) = module(ABOUT, COUNT);
        game.switch("probe", true).unwrap();
        launcher.set(&about, "key", &json!(-99)).unwrap();
        launcher.set(&about, "key", &json!("no")).unwrap();
        assert!(game.refresh() && !game.refresh());
        assert!(game.on(&about) && game.numbers(&about) == [2., -99.]);
        game.profile(2);
        assert!(!game.on(&about) && !game.begun());
        launcher.copy(1, 2).unwrap();
        assert!(game.refresh() && game.on(&about));
        std::fs::write(&file, "{").unwrap();
        let (_, problem) = Choices::open(&file, 1);
        assert!(problem.is_some() && folder.path().join("plugins.json.damaged").is_file());
    }

    #[test]
    fn the_game_reaches_a_plugin_as_it_was() {
        use crate::live::{Text, Wire};
        let mut game = Game::default();
        game.player.x = -29_999_999.25;
        game.server.address = Text::new("mc.example.org");
        game.fight.reach = 2.75;
        let mut bytes = Vec::new();
        game.put(&mut |b| bytes.extend_from_slice(b));
        assert!(bytes.len() <= crate::live::ROOM, "{} bytes", bytes.len());
        assert_eq!(Game::take(&mut &bytes[..]), game);
        // A plugin made for a newer Kestrel sees zeros at the end.
        assert_eq!(Game::take(&mut &bytes[..100]).fight.reach, 0.);
        assert_eq!(Text::<4>::new("abcé").str(), "abc");
        let shown = [(1.05, 1), (-0.04, 1), (12.345, 2), (7., 0)];
        let shown = shown.map(|(n, d)| crate::live::Fixed(n, d).to_string());
        assert_eq!(shown, ["1.1", "0.0", "12.35", "7"]);
    }
}
