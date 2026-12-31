//! Runs every plugin that is on, away from the thread that draws the game.
use crate::{
    About, Choices, Guest,
    live::{Game, Pressed, SETTINGS, Text},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

/// A color that a plugin asks for: one of its own, such as 0xff8000, or one of
/// `GOOD`, `WARN` and `BAD`, which the theme decides.
pub type Tint = Option<i32>;
/// One line of what a plugin shows. The theme decides how it looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Text {
        label: String,
        value: String,
        /// Such as ms, or empty.
        unit: String,
        /// Its color, unless it is the usual one.
        tint: Tint,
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
        unit: String,
        tint: Tint,
    },
    Effect {
        id: i32,
        name: String,
        value: String,
        tint: Tint,
    },
    /// A place in a grid. `id` is 0 when it is empty.
    Slot {
        id: i32,
        kind: i32,
        count: i32,
    },
    /// Something on a line, from 0 to 1.
    Mark {
        at: f32,
        kind: String,
        name: String,
    },
    /// Bars from 0 to 1, and whether each stands out.
    Bars(Vec<(f32, bool)>),
    /// The same with a name for all of them.
    Chart(String, Vec<(f32, bool)>),
    /// Something to press.
    Button {
        name: String,
        /// The main step.
        main: bool,
        /// A question before it, and what would happen.
        ask: Option<(String, String)>,
    },
    /// One of a few pages.
    Tab {
        name: String,
        on: bool,
    },
    /// One of several places to press, such as an island on a map: from 0 to 1 across and down.
    Spot {
        name: String,
        at: [f32; 2],
        on: bool,
    },
    /// A line of a table, or the names of its columns.
    Cells {
        head: bool,
        all: Vec<String>,
        /// The color of the last one.
        tint: Tint,
    },
    /// Something to tick off.
    Check {
        id: i32,
        name: String,
        on: bool,
    },
    /// Room to type, and the button that sends it.
    Field {
        hint: String,
        button: String,
    },
    Huge(String),
    Note(String),
    /// Said where there is nothing else.
    Nothing(String),
}
/// A plugin's latest answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub rows: Vec<Row>,
    /// For its widget in the pause menu, if it also shows something elsewhere.
    pub widget: Vec<Row>,
    /// For a screen of its own.
    pub screen: Vec<Row>,
    pub changes: BTreeMap<&'static str, f32>,
}

/// Presses that can wait. A plugin takes one with each update.
const PRESSES: usize = 32;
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
    /// Buttons the player pressed: the plugin, the button and the text that belongs
    /// to it, oldest first.
    pressed: Vec<[String; 3]>,
    /// The plugin whose own screen is open.
    open: String,
    /// Plugins that stopped: the id, the name and why.
    problems: Vec<[String; 3]>,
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
    /// Those of them that stopped by themselves, and why.
    stopped: BTreeMap<String, String>,
    shown: BTreeMap<String, Shown>,
}

fn work(desk: &(Mutex<Desk>, Condvar)) {
    let (lock, bell) = desk;
    let mut list = Vec::<Work>::new();
    loop {
        let (game, held, mut pressed, open) = {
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
                if let Some((game, held)) = d.game.take() {
                    break (game, held, std::mem::take(&mut d.pressed), d.open.clone());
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
            let press = pressed.iter().position(|p| p[0] == w.guest.about.id);
            let [_, button, typed] = press.map(|i| pressed.remove(i)).unwrap_or_default();
            game.pressed = Pressed {
                button: Text::new(&button),
                typed: Text::new(&typed),
                open: u8::from(open == w.guest.about.id),
            };
            let answer = w.guest.update(&game);
            let fine = answer.is_ok();
            answers.push((w.guest.about.id.clone(), w.guest.about.name.clone(), answer));
            fine
        });
        let Ok(mut d) = lock.lock() else { return };
        // The rest waits for the plugin's next turn, before newer ones.
        pressed.append(&mut d.pressed);
        pressed.retain(|p| list.iter().any(|w| w.guest.about.id == p[0]));
        d.pressed = pressed;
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
                    d.problems.push([id, name, e]);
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
            stopped: BTreeMap::new(),
            shown: BTreeMap::new(),
        })
    }
    pub fn all(&self) -> impl Iterator<Item = &About> {
        self.all.iter().map(|a| &a.0)
    }
    pub fn find(&self, id: &str) -> Option<&About> {
        self.all().find(|a| a.id == id)
    }
    /// Use these plugins from now on. One whose new file doesn't start stays as
    /// it was. Returns the names of those that are new or different, and what
    /// went wrong. Call `choose` afterwards.
    pub fn renew(&mut self, mut all: Vec<(About, Vec<u8>)>) -> (Vec<String>, Vec<String>) {
        let (mut fresh, mut problems) = (Vec::new(), Vec::new());
        for new in &mut all {
            let old = self.all.iter().find(|a| a.0.id == new.0.id);
            if old.is_some_and(|old| old.1 == new.1) {
                continue;
            }
            if let (Some(old), Err(e)) = (old, Guest::new(new.0.clone(), &new.1)) {
                problems.push(format!(
                    "The new {} doesn't start, so the one before keeps running. {e}",
                    new.0.name
                ));
                *new = old.clone();
                continue;
            }
            // Without this, `choose` would leave the old one running.
            self.again(&new.0.id);
            fresh.push(new.0.name.clone());
        }
        self.all = all;
        (fresh, problems)
    }
    /// Start a plugin anew with the next `choose`.
    pub fn again(&mut self, id: &str) {
        self.running.remove(id);
        self.stopped.remove(id);
    }
    /// Why a plugin that is on doesn't run any more.
    pub fn stopped(&self, id: &str) -> Option<&str> {
        self.stopped.get(id).map(String::as_str)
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
        self.stopped.retain(|id, _| self.running.contains(id));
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
    /// The plugin whose own screen is open now, or "".
    pub fn open(&self, id: &str) {
        if let Ok(mut d) = self.desk.0.lock()
            && d.open != id
        {
            d.open = id.into();
        }
    }
    /// The player pressed one of a plugin's buttons, maybe after typing something.
    pub fn press(&self, id: &str, button: &str, typed: &str) {
        if let Ok(mut d) = self.desk.0.lock()
            && d.pressed.len() < PRESSES
        {
            d.pressed.push([id, button, typed].map(Into::into));
        }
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
    /// The same without looking for something newer.
    pub fn latest(&self) -> &BTreeMap<String, Shown> {
        &self.shown
    }
    /// Everything the plugins want changed.
    pub fn changes(&self) -> BTreeMap<&'static str, f32> {
        let all = self.shown.values();
        all.flat_map(|s| s.changes.iter().map(|(k, v)| (*k, *v)))
            .collect()
    }
    /// What to tell the player about plugins that stopped since the last call.
    pub fn problems(&mut self) -> Vec<String> {
        let desk = self.desk.0.lock();
        let new = desk.map(|mut d| std::mem::take(&mut d.problems));
        let new = new.unwrap_or_default().into_iter();
        new.map(|[id, name, why]| {
            let said = format!("{name} stopped. {why}");
            self.stopped.insert(id, why);
            said
        })
        .collect()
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
    fn a_button_reaches_its_plugin_once() {
        // Shows how many updates came with a button that begins with an A.
        const PRESSED: &str = "(i32.store8 (i32.const 9106) (i32.add (i32.load8_u (i32.const 9106)) (i32.eq (i32.load8_u (global.get $button)) (i32.const 65)))) (i64.const 39084202393618)";
        let mut start = 0;
        let game = Game {
            pressed: Pressed {
                button: Text::new("Add"),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bytes = Vec::new();
        crate::live::Wire::put(&game, &mut |b| bytes.extend_from_slice(b));
        while !bytes[start..].starts_with(b"Add") {
            start += 1;
        }
        let text = format!(
            r#"(module (memory (export "memory") 1 4) (global $button i32 (i32.const {start}))
              (data (i32.const 9100) "row\tA\t0\nbutton\tAdd")
              (func (export "kestrel_input_v2") (result i32) i32.const 0)
              (func (export "kestrel_update_v2") (param i32) (result i64) {PRESSED}))"#
        );
        let about: About = serde_json::from_str(
            r#"{"id":"counter","name":"Counter","note":"A test","group":"Pause menu","sizes":["small","wide"],"on":true}"#,
        )
        .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        let mut plugins = Plugins::new(vec![(about, wat::parse_str(text).unwrap())]).unwrap();
        assert!(plugins.choose(&choices).is_empty());
        let shows = |n: &str| {
            let value = n.to_string();
            let label = "A".into();
            let text = Row::Text {
                label,
                value,
                unit: String::new(),
                tint: None,
            };
            let add = Row::Button {
                name: "Add".into(),
                main: false,
                ask: None,
            };
            vec![text, add]
        };
        wait(&mut plugins, |s| {
            s.get("counter").is_some_and(|s| s.rows == shows("0"))
        });
        plugins.press("counter", "Add", "");
        plugins.press("counter", "Add", "typed");
        plugins.press("counter", "Other", "");
        plugins.press("gone", "Add", "");
        wait(&mut plugins, |s| s["counter"].rows == shows("2"));
        for _ in 0..60 {
            plugins.submit(Game::default(), &[]);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(plugins.shown().0["counter"].rows, shows("2"));
    }

    #[test]
    fn a_new_file_takes_over_while_the_plugin_runs() {
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        choices.switch("probe", true).unwrap();
        let old = module(ABOUT, "(i64.const 0)");
        let mut plugins = Plugins::new(vec![old.clone()]).unwrap();
        plugins.choose(&choices);
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(plugins.renew(vec![old.clone()]), (names(&[]), names(&[])));
        // A file that can't start leaves the working one alone.
        let (_, problems) = plugins.renew(vec![(old.0.clone(), b"no".to_vec())]);
        assert!(problems[0].contains("the one before keeps running"));
        assert_eq!(plugins.all[0].1, old.1);
        assert!(plugins.running.contains("probe"));

        let new = module(ABOUT, "(loop br 0) unreachable");
        assert_eq!(plugins.renew(vec![new]), (names(&["Probe"]), names(&[])));
        plugins.choose(&choices);
        let mut told = Vec::new();
        for _ in 0..500 {
            plugins.submit(Game::default(), &[]);
            told.extend(plugins.problems());
            if !told.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(told, ["Probe stopped. It took too long."]);
    }

    #[test]
    fn a_plugin_that_never_ends_stops_and_can_start_again() {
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
        assert_eq!(problems, ["Probe stopped. It took too long."]);
        // It stays that way whatever else changes, until someone starts it again.
        assert!(plugins.choose(&choices).is_empty());
        assert_eq!(plugins.stopped("probe"), Some("It took too long."));
        plugins.again("probe");
        plugins.choose(&choices);
        assert!(plugins.stopped("probe").is_none());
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
        // What older plugins know has to fit into their smaller room.
        let mut new = 0;
        game.duel.put(&mut |b| new += b.len());
        game.sky.put(&mut |b| new += b.len());
        assert!(bytes.len() - new <= crate::live::SHORT);
        assert_eq!(Game::take(&mut &bytes[..]), game);
        // A plugin made for a newer Sparrow sees zeros at the end.
        assert_eq!(Game::take(&mut &bytes[..100]).fight.reach, 0.);
        assert_eq!(Text::<4>::new("abcé").str(), "abc");
        let short = [0., -1234., 9999., 12345., 1234567., 9.876e9];
        let short = short.map(|n| crate::live::Short(n).to_string());
        assert_eq!(short, ["0", "-1,234", "9,999", "12.3k", "1.23M", "9.88B"]);
        let spans = [7, 312, 7500, 183600].map(|s| crate::live::Span(s).to_string());
        assert_eq!(spans, ["0:07", "5:12", "2h 5m", "2d 3h"]);
        let shown = [(1.05, 1), (-0.04, 1), (12.345, 2), (7., 0)];
        let shown = shown.map(|(n, d)| crate::live::Fixed(n, d).to_string());
        assert_eq!(shown, ["1.1", "0.0", "12.35", "7"]);
    }
}
