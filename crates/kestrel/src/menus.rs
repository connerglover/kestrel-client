//! Kestrel's menus ask for things by name and show lists that the game sends as JSON, as
//! `mod/src/kestrel/{News,Requests}.java` do for 1.8.9. This is the same for today's game.
use crate::{files, hud::spans, maker, maker::Maker, paper, skins::Skins};
use chrono::{DateTime, Datelike, Local};
use kestrel_seam::{Answer, Ask, Create, Here, Key, News, Server, World};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    time::Instant,
};

/// The names of LWJGL's keys in the game's options, by their numbers.
const KEYS: &[(&str, i32)] = &[
    ("escape", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("minus", 12),
    ("equal", 13),
    ("backspace", 14),
    ("tab", 15),
    ("q", 16),
    ("w", 17),
    ("e", 18),
    ("r", 19),
    ("t", 20),
    ("y", 21),
    ("u", 22),
    ("i", 23),
    ("o", 24),
    ("p", 25),
    ("left.bracket", 26),
    ("right.bracket", 27),
    ("enter", 28),
    ("left.control", 29),
    ("a", 30),
    ("s", 31),
    ("d", 32),
    ("f", 33),
    ("g", 34),
    ("h", 35),
    ("j", 36),
    ("k", 37),
    ("l", 38),
    ("semicolon", 39),
    ("apostrophe", 40),
    ("grave.accent", 41),
    ("left.shift", 42),
    ("backslash", 43),
    ("z", 44),
    ("x", 45),
    ("c", 46),
    ("v", 47),
    ("b", 48),
    ("n", 49),
    ("m", 50),
    ("comma", 51),
    ("period", 52),
    ("slash", 53),
    ("right.shift", 54),
    ("keypad.multiply", 55),
    ("left.alt", 56),
    ("space", 57),
    ("caps.lock", 58),
    ("f1", 59),
    ("f2", 60),
    ("f3", 61),
    ("f4", 62),
    ("f5", 63),
    ("f6", 64),
    ("f7", 65),
    ("f8", 66),
    ("f9", 67),
    ("f10", 68),
    ("num.lock", 69),
    ("scroll.lock", 70),
    ("keypad.7", 71),
    ("keypad.8", 72),
    ("keypad.9", 73),
    ("keypad.subtract", 74),
    ("keypad.4", 75),
    ("keypad.5", 76),
    ("keypad.6", 77),
    ("keypad.add", 78),
    ("keypad.1", 79),
    ("keypad.2", 80),
    ("keypad.3", 81),
    ("keypad.0", 82),
    ("keypad.decimal", 83),
    ("f11", 87),
    ("f12", 88),
    ("keypad.enter", 156),
    ("right.control", 157),
    ("keypad.divide", 181),
    ("right.alt", 184),
    ("home", 199),
    ("up", 200),
    ("page.up", 201),
    ("left", 203),
    ("right", 205),
    ("end", 207),
    ("down", 208),
    ("page.down", 209),
    ("insert", 210),
    ("delete", 211),
];
const MOUSE: [&str; 3] = ["left", "right", "middle"];

fn key_code(name: &str) -> i32 {
    if let Some(button) = name.strip_prefix("key.mouse.") {
        let at = MOUSE.iter().position(|b| *b == button);
        let at = at.or_else(|| Some(button.parse::<usize>().ok()?.saturating_sub(1)));
        return at.map_or(0, |at| at as i32 - 100);
    }
    let name = name.strip_prefix("key.keyboard.").unwrap_or(name);
    KEYS.iter().find(|k| k.0 == name).map_or(0, |k| k.1)
}
fn key_name(code: i32) -> String {
    if code < 0 {
        let at = (code + 100).max(0) as usize;
        return match MOUSE.get(at) {
            Some(name) => format!("key.mouse.{name}"),
            None => format!("key.mouse.{}", at + 1),
        };
    }
    let known = KEYS.iter().find(|k| k.1 == code).map_or("unknown", |k| k.0);
    format!("key.keyboard.{known}")
}
/// What a menu calls a key.
fn key_label(name: &str) -> String {
    if let Some(button) = name.strip_prefix("key.mouse.") {
        return match button {
            "left" => "Left click".into(),
            "right" => "Right click".into(),
            "middle" => "Middle click".into(),
            _ => format!("Mouse {button}"),
        };
    }
    let name = name.strip_prefix("key.keyboard.").unwrap_or(name);
    let sign = match name {
        "unknown" => "",
        "slash" => "/",
        "backslash" => "\\",
        "period" => ".",
        "comma" => ",",
        "minus" => "-",
        "equal" => "=",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave.accent" => "`",
        "left.bracket" => "[",
        "right.bracket" => "]",
        "left.control" => "Left Ctrl",
        "right.control" => "Right Ctrl",
        _ => {
            let word = |w: &str| {
                let first = w.chars().next().map(|c| c.to_ascii_uppercase());
                let rest = w.chars().skip(1);
                first.into_iter().chain(rest).collect::<String>()
            };
            return name.split('.').map(word).collect::<Vec<_>>().join(" ");
        }
    };
    sign.into()
}

/// How a value of Kestrel's options stands in the game's file.
#[derive(Clone, Copy)]
enum As {
    On,
    /// `ours = theirs * times + from`
    Num(f64, f64),
    /// What Kestrel calls each of the file's words.
    Pick(&'static [(&'static str, &'static str)]),
}
const OPTIONS: &[(&str, &str, As)] = &[
    ("fullscreen", "fullscreen", As::On),
    ("vsync", "enableVsync", As::On),
    ("invert", "invertYMouse", As::On),
    ("sensitivity", "mouseSensitivity", As::Num(2., 0.)),
    ("fov", "fov", As::Num(40., 70.)),
    ("max_fps", "maxFps", As::Num(1., 0.)),
    ("view", "renderDistance", As::Num(1., 0.)),
    (
        "gui",
        "guiScale",
        As::Pick(&[
            ("Auto", "0"),
            ("Small", "1"),
            ("Normal", "2"),
            ("Large", "3"),
        ]),
    ),
    (
        "mc_particles",
        "particles",
        As::Pick(&[("All", "0"), ("Fewer", "1"), ("Minimal", "2")]),
    ),
    ("mip", "mipmapLevels", As::Num(1., 0.)),
    (
        "graphics",
        "graphicsPreset",
        As::Pick(&[("Fancy", "\"fancy\""), ("Fast", "\"fast\"")]),
    ),
    (
        "smooth",
        "ao",
        As::Pick(&[("Full", "true"), ("Off", "false")]),
    ),
    ("bright", "gamma", As::Num(100., 0.)),
    (
        "old_clouds",
        "renderClouds",
        As::Pick(&[
            ("Fancy", "\"true\""),
            ("Fast", "\"fast\""),
            ("Off", "\"false\""),
        ]),
    ),
    ("entity_shadows", "entityShadows", As::On),
    ("mc_vignette", "vignette", As::On),
    ("mc_leaves", "cutoutLeaves", As::On),
    // These are in a file of their own, `horizon-graphics.txt`.
    ("mc_sky", "sky", As::On),
    ("mc_fog", "fog", As::On),
    ("mc_weather", "weather", As::On),
    ("mc_moves", "animatedTextures", As::On),
    // And this is in `horizon-extras.txt`.
    ("mc_layers", "threeDSkinLayers", As::On),
    ("s_master", "soundCategory_master", As::Num(100., 0.)),
    ("s_music", "soundCategory_music", As::Num(100., 0.)),
    ("s_records", "soundCategory_record", As::Num(100., 0.)),
    ("s_weather", "soundCategory_weather", As::Num(100., 0.)),
    ("s_blocks", "soundCategory_block", As::Num(100., 0.)),
    ("s_hostile", "soundCategory_hostile", As::Num(100., 0.)),
    ("s_friendly", "soundCategory_neutral", As::Num(100., 0.)),
    ("s_players", "soundCategory_player", As::Num(100., 0.)),
    ("s_ambient", "soundCategory_ambient", As::Num(100., 0.)),
    ("sk_cape", "modelPart_cape", As::On),
    ("sk_hat", "modelPart_hat", As::On),
    ("sk_jacket", "modelPart_jacket", As::On),
    ("sk_la", "modelPart_left_sleeve", As::On),
    ("sk_ra", "modelPart_right_sleeve", As::On),
    ("sk_ll", "modelPart_left_pants_leg", As::On),
    ("sk_rl", "modelPart_right_pants_leg", As::On),
    (
        "chat_show",
        "chatVisibility",
        As::Pick(&[("All", "0"), ("Commands only", "1"), ("Hidden", "2")]),
    ),
    ("chat_scale", "chatScale", As::Num(100., 0.)),
    ("chat_opacity", "chatOpacity", As::Num(90., 10.)),
    ("chat_width", "chatWidth", As::Num(280., 40.)),
    ("chat_closed", "chatHeightUnfocused", As::Num(160., 20.)),
    ("chat_open", "chatHeightFocused", As::Num(160., 20.)),
    ("chat_colors", "chatColors", As::On),
    ("chat_links", "chatLinks", As::On),
    ("chat_ask", "chatLinksPrompt", As::On),
    ("debug_less", "reducedDebugInfo", As::On),
    ("unicode", "forceUnicodeFont", As::On),
];

fn options_news(file: &str) -> Value {
    let line = |key: &str| {
        file.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
    };
    let mut all = Map::new();
    for (ours, theirs, how) in OPTIONS {
        let Some(value) = line(theirs) else { continue };
        let value = match how {
            As::On => json!(value == "true"),
            As::Num(times, from) => {
                let Ok(n) = value.parse::<f64>() else {
                    continue;
                };
                // Halves survive this, and what is left over from the file doesn't show.
                json!(((n * times + from) * 1000.).round() / 1000.)
            }
            As::Pick(words) => {
                let known = words.iter().find(|w| w.1 == value);
                json!(known.unwrap_or(&words[0]).0)
            }
        };
        all.insert((*ours).into(), value);
    }
    all.into()
}
/// A line for the game's file, or nothing for an option that it doesn't have.
fn option_ask(id: &str, to: &Value) -> Option<(String, String)> {
    let (_, theirs, how) = OPTIONS.iter().find(|o| o.0 == id)?;
    let value = match how {
        As::On => to.as_bool()?.to_string(),
        As::Num(times, from) => {
            let n = (to.as_f64()? - from) / times;
            // The file has whole numbers for some, and those don't read with a dot.
            if *times == 1. {
                (n.round() as i64).to_string()
            } else {
                n.to_string()
            }
        }
        // The file quotes some words, and the game takes them without.
        As::Pick(words) => {
            let word = words.iter().find(|w| Some(w.0) == to.as_str())?;
            word.1.trim_matches('"').into()
        }
    };
    Some(((*theirs).into(), value))
}

/// Says that the options of 1.8.9 were taken over.
const MOVED: &str = "kestrel-moved.txt";
/// The launcher keeps Minecraft 1.8.9 beside this one. What the player set there counts here
/// too, once, and what they change afterwards stays apart.
pub fn take_over(game: &Path) {
    let there = game.with_file_name("game").join("options.txt");
    if game.file_name().is_none_or(|n| n != "26.4.1") || game.join(MOVED).exists() {
        return;
    }
    let Ok(old) = std::fs::read_to_string(there) else {
        return;
    };
    let own = game.join("options.txt");
    let all = taken_over(&old, &std::fs::read_to_string(&own).unwrap_or_default());
    let done = kestrel_store::write_whole(&own, all.as_bytes());
    let done = done.map_err(|p| p.to_string()).and_then(|()| {
        let said = "The options of Minecraft 1.8.9 were taken over.\n";
        std::fs::write(game.join(MOVED), said).map_err(|p| p.to_string())
    });
    if let Err(problem) = done {
        log::warn!("Could not take over the options of 1.8.9. {problem}");
    }
}
/// The lines of `now` with what `old`, a file of 1.8.9, says in the words of this version.
fn taken_over(old: &str, now: &str) -> String {
    let mut lines: Vec<(&str, String)> = now
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(key, value)| (key, value.to_string()))
        .collect();
    let same = [
        "advancedItemTooltips",
        "bobView",
        "hideServerAddress",
        "pauseOnLostFocus",
    ];
    for (key, value) in old.lines().filter_map(|l| l.split_once(':')) {
        let known = OPTIONS.iter().any(|o| o.1 == key) || same.contains(&key);
        let (key, value) = match (key, value) {
            ("ao", _) => (key, (value != "0").to_string()),
            ("renderClouds", _) => (key, format!("\"{value}\"")),
            ("fancyGraphics", "true") => ("graphicsPreset", "\"fancy\"".into()),
            ("fancyGraphics", _) => ("graphicsPreset", "\"fast\"".into()),
            ("lang", _) => (key, value.to_lowercase()),
            _ if key.starts_with("key_key.") => match value.parse() {
                Ok(code) => (key, key_name(code)),
                Err(_) => continue,
            },
            _ if known => (key, value.into()),
            _ => continue,
        };
        // Keys that only 1.8.9 has stay out.
        match lines.iter_mut().find(|l| l.0 == key) {
            Some(line) => line.1 = value,
            None if key.starts_with("key_") && !BOTH.contains(&&key[8..]) => {}
            None => lines.push((key, value)),
        }
    }
    lines.iter().map(|(key, value)| format!("{key}:{value}\n")).collect()
}
/// The keys that both versions have.
const BOTH: [&str; 27] = [
    "attack", "use", "forward", "left", "back", "right", "jump", "sneak", "sprint", "drop",
    "inventory", "chat", "playerlist", "pickItem", "command", "screenshot", "togglePerspective",
    "fullscreen", "hotbar.1", "hotbar.2", "hotbar.3", "hotbar.4", "hotbar.5", "hotbar.6",
    "hotbar.7", "hotbar.8", "hotbar.9",
];

const DAY: i64 = 24 * 60 * 60 * 1000;
fn day(then: DateTime<Local>) -> String {
    let now = Local::now();
    match (now.date_naive() - then.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if now.year() == then.year() => then.format("%B %-d").to_string(),
        _ => then.format("%B %-d, %Y").to_string(),
    }
}
/// The day, and with the time.
fn when(time: i64) -> [String; 2] {
    let Some(then) = DateTime::from_timestamp_millis(time).filter(|_| time > 0) else {
        return Default::default();
    };
    let then = then.with_timezone(&Local);
    let day = day(then);
    let clock = format!("{day}, {}", then.format("%-I:%M %p"));
    [day, clock]
}
fn ago(time: i64) -> String {
    let minutes = (Local::now().timestamp_millis() - time).max(0) / 60_000;
    let hours = minutes / 60;
    match () {
        () if minutes < 2 => "just now".into(),
        () if minutes < 60 => format!("{minutes} minutes ago"),
        () if hours == 1 => "an hour ago".into(),
        () if hours < 24 => format!("{hours} hours ago"),
        () if hours < 48 => "yesterday".into(),
        () if hours < 24 * 14 => format!("{} days ago", hours / 24),
        () => format!("on {}", when(time)[0]),
    }
}
/// The number of this Minecraft's resource packs.
const FORMAT: i64 = 104;
/// How `kestrel-places.json` names a server.
fn server_id(address: &str) -> String {
    format!("server:{}", address.trim().to_lowercase())
}
fn bytes(size: u64) -> String {
    match size >> 20 {
        0 => format!("{} KB", (size >> 10).max(1)),
        all => format!("{all} MB"),
    }
}
fn lasted(seconds: f64) -> String {
    match (seconds / 60.) as u64 {
        0 => String::new(),
        minutes @ 1..60 => format!("{minutes} min"),
        minutes => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}
const MODES: [&str; 4] = ["Survival", "Creative", "Adventure", "Spectator"];
/// The game rules in the menu, and what each is when it's off and on.
const RULES: [(&str, &str, [&str; 2]); 6] = [
    (
        "keep_inventory",
        "Keep items after dying",
        ["false", "true"],
    ),
    ("advance_time", "Time passes", ["false", "true"]),
    ("spawn_mobs", "Creatures appear", ["false", "true"]),
    (
        "mob_griefing",
        "Creatures can change blocks",
        ["false", "true"],
    ),
    (
        "fire_spread_radius_around_player",
        "Fire spreads",
        ["0", "128"],
    ),
    (
        "natural_health_regeneration",
        "Health comes back over time",
        ["false", "true"],
    ),
];
const LEVELS: [&str; 4] = ["Peaceful", "Easy", "Normal", "Hard"];
fn mode(id: i32, hardcore: bool) -> &'static str {
    if hardcore {
        return "Hardcore";
    }
    MODES.get(id as usize).unwrap_or(&"")
}
/// A picture for a menu, with its age so that a new one shows.
fn picture(file: PathBuf) -> String {
    let changed = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    let since = changed.and_then(|c| c.duration_since(std::time::UNIX_EPOCH).ok());
    since.map_or_else(String::new, |s| {
        format!("{}|{}", file.display(), s.as_millis())
    })
}

/// What the menus know, and the work with files that goes on beside the game.
pub struct Menus {
    game: PathBuf,
    /// Lines of news for `Host::tell`.
    pub next: Map<String, Value>,
    worlds: Vec<World>,
    servers: Vec<Server>,
    keys: Vec<Key>,
    languages: Vec<[String; 2]>,
    language: String,
    packs: Vec<String>,
    stars: BTreeSet<String>,
    played: files::Played,
    /// The server the player is on, and since when that isn't counted yet.
    on: Option<(String, Instant)>,
    /// How large worlds are, by their folder and when they changed. None while it is counted.
    sizes: HashMap<String, Option<u64>>,
    /// What packs say about themselves, by their file and when it changed.
    said: HashMap<String, (String, Option<PathBuf>, bool)>,
    /// Pictures of servers, by their address.
    icons: HashMap<String, String>,
    /// The control that waits for a key.
    pub listening: String,
    /// Which place the first screen shows.
    spot: String,
    /// All of those, the last one first.
    places: Vec<String>,
    /// The folder of the open world.
    open: String,
    /// The world to delete once the game has left it, and whether for good.
    leaving: Option<(String, bool)>,
    /// The server that was removed last, and where it was.
    gone: Option<(usize, Server)>,
    pub skins: Skins,
    /// The new flat world's layers, while the menu shows them.
    maker: Option<Maker>,
    /// The game's letters, for pictures of the chat.
    pub letters: Option<image::RgbaImage>,
    done: (Sender<String>, Receiver<String>),
    measured: (Sender<(String, u64)>, Receiver<(String, u64)>),
}
impl Menus {
    pub fn new(game: PathBuf) -> Self {
        let (stars, played) = files::read_places(&game);
        Self {
            // This game has no customized worlds.
            next: Map::from_iter([("set".into(), json!({"later": true}))]),
            worlds: Vec::new(),
            servers: Vec::new(),
            keys: Vec::new(),
            languages: Vec::new(),
            language: String::new(),
            packs: Vec::new(),
            stars,
            played,
            on: None,
            sizes: HashMap::new(),
            said: HashMap::new(),
            icons: HashMap::new(),
            listening: String::new(),
            spot: String::new(),
            places: Vec::new(),
            open: String::new(),
            leaving: None,
            gone: None,
            skins: Skins::new(&game),
            maker: None,
            letters: None,
            done: channel(),
            measured: channel(),
            game,
        }
    }
    fn saves(&self) -> PathBuf {
        self.game.join("saves")
    }
    pub fn tell(&mut self, name: &str, what: impl Into<Value>) {
        self.next.insert(name.into(), what.into());
    }
    fn say(&mut self, text: impl Into<String>) {
        self.tell("say", text.into());
        self.tell("undo", "");
    }

    /// Files that were worked on beside the game are ready.
    pub fn catch_up(&mut self, asks: &mut Vec<Ask>) {
        while let Ok(said) = self.done.1.try_recv() {
            self.say(said);
            asks.push(Ask::News);
        }
        if let Some(skins) = self.skins.catch_up(false, asks) {
            self.tell("skins", skins);
        }
        let mut more = false;
        while let Ok((key, size)) = self.measured.1.try_recv() {
            self.sizes.insert(key, Some(size));
            more = true;
        }
        if more {
            self.tell_worlds();
        }
        if self.on.as_ref().is_some_and(|o| o.1.elapsed().as_secs() >= 60) {
            self.count();
        }
    }
    /// Add the time on this server to what is known.
    fn count(&mut self) {
        let Some((id, since)) = &mut self.on else {
            return;
        };
        // A computer that slept wasn't playing.
        *self.played.entry(id.clone()).or_default() += since.elapsed().as_secs_f64().min(65.);
        *since = Instant::now();
        files::keep_places(&self.game, &self.stars, &self.played);
    }
    /// How large a world is. It is counted beside the game, and empty until then.
    fn size(&mut self, folder: PathBuf) -> String {
        let key = picture(folder.join("level.dat"));
        match self.sizes.get(&key) {
            Some(size) => size.map_or_else(String::new, bytes),
            None => {
                self.sizes.insert(key.clone(), None);
                let to = self.measured.0.clone();
                std::thread::spawn(move || to.send((key, files::measure(&folder))));
                String::new()
            }
        }
    }
    fn aside(&self, work: impl FnOnce() -> Result<String, String> + Send + 'static) {
        let to = self.done.0.clone();
        std::thread::spawn(move || {
            let said = work().unwrap_or_else(|problem| {
                log::error!("Could not finish with a world's files. {problem}");
                "That didn't work. Check that the disk has space.".into()
            });
            let _ = to.send(said);
        });
    }

    pub fn news(&mut self, news: News, asks: &mut Vec<Ask>) {
        match news {
            News::Options(file) => {
                self.tell("options", options_news(&file));
                let line = |key: &str| file.lines().find_map(|l| l.strip_prefix(key));
                self.language = line("lang:").unwrap_or("en_us").into();
                self.packs = line("resourcePacks:")
                    .and_then(|p| serde_json::from_str(p).ok())
                    .unwrap_or_default();
                self.tell_languages();
                self.tell_packs();
            }
            News::Keys(keys) => {
                self.keys = keys;
                self.tell_keys();
            }
            News::Languages(all) => self.languages = all,
            News::Worlds(worlds) => {
                self.tell("home", true);
                self.worlds = worlds;
                if let Some((world, whole)) = self.leaving.take() {
                    self.delete(&world, whole);
                    asks.push(Ask::News);
                }
                self.tell_worlds();
                self.first(asks);
            }
            News::Servers(servers) => {
                let same = self.servers.len() == servers.len()
                    && self.servers.iter().zip(&servers).all(|(a, b)| a.address == b.address);
                self.servers = servers;
                self.tell_servers();
                if !same {
                    self.tell_worlds();
                    self.first(asks);
                }
            }
            News::Here(here) => {
                if here.is_some() {
                    self.tell("home", false);
                }
                let here = here.map_or(Value::Null, |h| self.here(&h));
                self.tell("here", here);
            }
            News::Loading(name) => self.tell("loading", name),
            News::Say(text) => self.say(text),
            News::Place(place) => {
                self.count();
                let at = place.filter(|p| !p.address.is_empty());
                self.on = at.map(|p| (server_id(&p.address), Instant::now()));
            }
            // These aren't about a menu.
            News::Players(_)
            | News::Sky(_)
            | News::Arrived
            | News::Clip(_)
            | News::Taped
            | News::View(_)
            | News::Tip(_) => {}
        }
    }
    /// One of the game's own screens, and words for the look's own fields.
    pub fn view(&mut self, news: Value) {
        let Value::Object(news) = news else { return };
        for (what, value) in news {
            if what == "stage" {
                self.spot = value["id"].as_str().unwrap_or_default().into();
            }
            match (self.next.get_mut(&what), value) {
                (Some(Value::Object(before)), Value::Object(more)) if what == "set" => {
                    before.extend(more);
                }
                (_, value) => self.tell(&what, value),
            }
        }
    }

    /// The menu starts where the player was last.
    fn first(&self, asks: &mut Vec<Ask>) {
        if let Some(first) = self.places.first() {
            asks.push(Ask::Home(vec!["first".into(), first.clone()]));
        }
    }
    fn star(&self, id: &str) -> bool {
        self.stars.contains(id)
    }
    fn tell_worlds(&mut self) {
        let mut list = Vec::new();
        let mut places = Vec::new();
        self.worlds.sort_by_key(|w| -w.played);
        for w in &self.worlds.clone() {
            let id = format!("world:{}", w.folder);
            let [day, clock] = when(w.played);
            let about = files::Level::read(&self.saves().join(&w.folder));
            let level = LEVELS.get(about.difficulty).unwrap_or(&"");
            let picture = picture(self.saves().join(&w.folder).join("icon.png"));
            let more = files::more(&self.saves().join(&w.folder));
            let size = self.size(self.saves().join(&w.folder));
            let mode = if w.broken {
                "Damaged"
            } else {
                mode(w.mode, w.hardcore)
            };
            list.push(json!({
                "id": w.folder, "name": w.name, "mode": mode, "level": level,
                "type": match more.kind {
                    "flat" => "Superflat",
                    "largeBiomes" => "Large biomes",
                    "amplified" => "Amplified",
                    "" => "",
                    _ => "Default",
                },
                "kind": more.kind, "code": "", "cheats": w.cheats, "day": day, "when": clock,
                "size": size, "seed": more.seed, "star": self.star(&id),
                "played": lasted(more.seconds),
                "newest": list.is_empty(), "picture": picture,
            }));
            places.push((
                w.played,
                json!({
                    "id": id, "name": w.name, "picture": picture,
                    "note": format!("{mode}, day {}", about.ticks / 24_000 + 1),
                    "when": format!("You left {}", ago(w.played)), "day": day,
                }),
            ));
        }
        // Favorites first, and otherwise as they are.
        list.sort_by_key(|w| w["star"] != true);
        self.tell("worlds", list);
        for s in &self.servers {
            let time = self.left(&s.address);
            if time > 0 {
                let [day, _] = when(time);
                places.push((
                    time,
                    json!({
                        "id": format!("server:{}", s.address), "name": s.name, "picture": "",
                        "note": s.address, "when": format!("You left {}", ago(time)), "day": day,
                    }),
                ));
            }
        }
        places.sort_by_key(|p| -p.0);
        let places: Vec<_> = places.into_iter().map(|p| p.1).collect();
        let ids = places.iter().filter_map(|p| Some(p["id"].as_str()?.into()));
        self.places = ids.collect();
        self.tell("places", places);
        let gone = files::trash(&self.game).into_iter();
        let gone = gone.map(|(id, name, left)| {
            let size = self.size(self.game.join(files::TRASH).join(&id));
            json!({"id": id, "name": name, "size": size, "left": left})
        });
        let gone: Value = gone.collect();
        self.tell("trash", gone);
    }
    /// When the player left a server, or 0. That is as old as what they saw there.
    fn left(&self, address: &str) -> i64 {
        let file = self.game.join(kestrel_seam::place_file(&format!("server:{address}")));
        let time = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        let time = time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        time.map_or(0, |t| t.as_millis() as i64)
    }
    fn tell_servers(&mut self) {
        for s in &self.servers {
            let icon = s.state.as_ref().and_then(Option::as_ref);
            let Some(png) = icon.and_then(|a| a.icon.as_ref()) else { continue };
            if !self.icons.contains_key(&s.address) {
                let file = files::small_picture(&self.game, &s.address, png);
                let file = file.map_or_else(String::new, picture);
                self.icons.insert(s.address.clone(), file);
            }
        }
        let one = |(at, s): (usize, &Server)| {
            let answered = s.state.as_ref().and_then(Option::as_ref);
            let state = match &s.state {
                None => "",
                Some(None) => "off",
                Some(Some(_)) => "on",
            };
            let lines = answered.map(|a| &a.lines[..]).unwrap_or_default();
            let spans = |l: &kestrel_seam::Words| spans(&l.runs, 0xdddddd, false);
            let note = lines.first().map(|l| l.runs.iter().map(|r| &*r.text));
            let note: String = note.into_iter().flatten().collect();
            let players = answered.and_then(|a| a.players);
            let time = self.left(&s.address);
            let [day, clock] = when(time);
            let seconds = self.played.get(&server_id(&s.address));
            json!({
                "id": at, "name": s.name, "address": s.address, "state": state,
                "note": note.trim(), "lines": lines.iter().map(spans).collect::<Value>(),
                "icon": self.icons.get(&s.address).map_or("", |i| i), "picture": "",
                "day": day, "when": clock, "played": lasted(seconds.copied().unwrap_or(0.)),
                "star": self.star(&format!("server:{}", s.address)),
                "find": format!("{} {}", s.name, s.address),
                "count": players.map_or(String::new(), |p| p[0].to_string()),
                "now": players.map_or(String::new(), |p| format!("{} of {}", p[0], p[1])),
                "ping": answered.map_or(-1, |a| a.ping), "packs": packs(s.packs),
            })
        };
        let mut all: Vec<_> = self.servers.iter().enumerate().map(one).collect();
        all.sort_by_key(|s| s["star"] != true);
        self.tell("servers", all);
    }
    fn tell_keys(&mut self) {
        let mut groups: Vec<(&str, Vec<Value>)> = Vec::new();
        let unset = "key.keyboard.unknown";
        for k in &self.keys {
            let twins = self.keys.iter().filter(|o| {
                // The keys of F3 only count while it is held.
                let apart = o.id.starts_with("key.debug.") != k.id.starts_with("key.debug.");
                o.id != k.id && o.key == k.key && k.key != unset && !apart
            });
            let twins: Vec<_> = twins.map(|o| &*o.label).collect();
            let one = json!({
                "id": k.id, "label": k.label, "key": key_label(&k.key), "code": key_code(&k.key),
                "twin": twins.join(", "), "changed": k.key != k.usual,
            });
            match groups.iter_mut().find(|g| g.0 == k.group) {
                Some(group) => group.1.push(one),
                None => groups.push((&k.group, vec![one])),
            }
        }
        let groups = groups.iter().map(|g| json!({"label": g.0, "keys": g.1}));
        let groups: Value = groups.collect();
        let changed = self.keys.iter().any(|k| k.key != k.usual);
        self.tell("keys", groups);
        self.tell("keys_changed", changed);
        self.tell("listening", self.listening.clone());
    }
    fn tell_languages(&mut self) {
        let one = |l: &[String; 2]| json!({"id": l[0], "name": l[1], "on": l[0] == self.language});
        let all: Value = self.languages.iter().map(one).collect();
        self.tell("languages", all);
    }
    fn tell_packs(&mut self) {
        let there = files::packs(&self.game);
        for id in &there {
            let name = id.strip_prefix("file/").unwrap_or(id);
            let key = picture(self.game.join("resourcepacks").join(name));
            let about = || files::pack(&self.game, id, FORMAT);
            let about = self.said.get(&key).cloned().unwrap_or_else(about);
            self.said.insert(key, about.clone());
            self.said.insert(id.clone(), about);
        }
        let one = |id: &str, on: bool| {
            let name = id.strip_prefix("file/").unwrap_or(id);
            let (note, file, warn) = self.said.get(id).cloned().unwrap_or_default();
            json!({
                "id": id, "name": name.trim_end_matches(".zip"), "note": note, "folder": "",
                "picture": file.map_or_else(String::new, picture), "on": on, "warn": warn,
                "fixed": false,
            })
        };
        let used = |id: &&String| self.packs.contains(id);
        let mut all: Vec<_> = { self.packs.iter().rev() }
            .filter(|id| there.contains(id))
            .map(|id| one(id, true))
            .collect();
        all.push(json!({
            "id": "", "name": "Minecraft", "folder": "", "picture": "",
            "note": "The game's own pictures and sounds, below the others",
            "on": true, "warn": false, "fixed": true,
        }));
        all.extend(there.iter().filter(|id| !used(id)).map(|id| one(id, false)));
        self.tell("packs", all);
    }
    fn here(&self, h: &Here) -> Value {
        let away = !h.address.is_empty();
        let mut one = json!({
            "mode": mode(h.mode, h.hardcore), "server": away, "hard": h.hardcore, "name": h.name,
        });
        let more = if away {
            json!({
                "address": h.address, "players": h.players.to_string(), "packs": packs(h.packs),
                "ping": if h.ping > 0 { format!("{} ms", h.ping) } else { String::new() },
            })
        } else {
            json!({
                "level": LEVELS.get(h.difficulty as usize).unwrap_or(&""),
                "fixed": h.hardcore || h.locked, "cheats": h.cheats,
                "port": h.port.map_or(String::new(), |p| p.to_string()),
                "rules": RULES.iter().filter_map(|&(id, label, _)| {
                    let (_, value) = h.rules.iter().find(|(name, _)| name == id)?;
                    Some(json!({"id": id, "label": label, "on": value != "false" && value != "0"}))
                }).collect::<Vec<_>>(),
                "seed": h.seed.map_or(String::new(), |s| s.to_string()),
            })
        };
        if let (Some(one), Value::Object(more)) = (one.as_object_mut(), more) {
            one.extend(more);
        }
        if let Some(death) = &h.death {
            let cause: String = death.runs.iter().map(|r| &*r.text).collect();
            let at = h.at.map(|n| n.to_string()).join(", ");
            let things = match h.keeps {
                Some(true) => "kept",
                Some(false) => "there",
                None => "",
            };
            one["death"] = json!({"cause": cause, "score": h.score, "at": at, "things": things});
        }
        one
    }

    /// A key that a control was waiting for, by its number. Mouse buttons count up from -100.
    pub fn heard(&mut self, code: i32, asks: &mut Vec<Ask>) {
        let id = std::mem::take(&mut self.listening);
        match code {
            1 => {}
            // Delete leaves it without a key.
            211 => asks.push(bind(&id, "key.keyboard.unknown")),
            _ => asks.push(bind(&id, &key_name(code))),
        }
        self.tell("listening", "");
    }

    /// One thing that a menu asks for: its name and what belongs to it.
    pub fn ask(&mut self, ask: &Value, answer: &mut Answer) {
        let word = |at: usize| match &ask[at] {
            Value::String(s) => s.trim().to_string(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        let number = |at: usize| {
            let n = ask[at].as_f64();
            n.or_else(|| ask[at].as_str()?.parse().ok()).unwrap_or(0.)
        };
        let first = word(1);
        let asks = &mut answer.asks;
        match &*word(0) {
            // Spaces around these matter.
            name if name.starts_with("view_") => {
                let word = |at: usize| match &ask[at] {
                    Value::String(s) => s.clone(),
                    _ => word(at),
                };
                asks.push(Ask::View([name.into(), word(1), word(2)]));
            }
            "replays" => asks.push(Ask::View([
                "replays".into(),
                format!("{first} {}", word(2)),
                word(3),
            ])),
            "replays_folder" => self.show(self.game.join("replays")),
            name if name.starts_with("replay_") => {
                let more = [word(2), word(3)].join(" ");
                asks.push(Ask::View([name.into(), first, more.trim_end().into()]));
            }
            "option" => match option_ask(&first, &ask[2]) {
                Some((key, value)) => asks.push(Ask::Option(key, value)),
                // Presets also set options that only the other game has.
                None => log::debug!("Kestrel's option {first} has no place in this game."),
            },
            "sound_use" => asks.push(Ask::Option("soundDevice".into(), first)),
            "exit" => answer.quit = true,
            "copy" => {
                asks.push(Ask::Copy(first));
                if !word(2).is_empty() {
                    self.say(word(2));
                }
            }
            "paste" => asks.push(Ask::Paste),
            // They come together with the pictures of the HUD.
            "art" => answer.art.extend(first.lines().filter_map(pack_picture)),
            "place_star" => {
                if !self.stars.remove(&first) {
                    self.stars.insert(first);
                }
                files::keep_places(&self.game, &self.stars, &self.played);
                self.tell_worlds();
                self.tell_servers();
            }
            name if name.starts_with("skin_") => self.skins.ask(name, &first, asks),
            "account" => asks.push(Ask::Become(kestrel_seam::Me {
                name: first,
                id: word(2),
                session: word(3),
            })),
            "home_step" => {
                let all = &self.places;
                if let Some(at) = all.iter().position(|p| *p == self.spot) {
                    let to = (at as i64 + number(1) as i64).rem_euclid(all.len() as i64);
                    asks.push(Ask::Home(vec!["go".into(), all[to as usize].clone()]));
                }
            }
            "home_go" | "home_sound" | "home_choice" | "home_look" => {
                let words = ask.as_array().into_iter().flatten().skip(1);
                let words = words.map(|w| w.as_str().map_or_else(|| w.to_string(), Into::into));
                let what = word(0).trim_start_matches("home_").to_string();
                // Nobody walks away in a skin they only tried on.
                if what == "look" && first != "you" {
                    self.skins.undo(asks);
                }
                asks.push(Ask::Home(std::iter::once(what).chain(words).collect()));
            }
            "home_play" => match first.split_once(':') {
                Some(("world", folder)) => self.play(folder, asks),
                Some((_, address)) => self.join(address, asks),
                None => {}
            },
            "world_play" => self.play(&first, asks),
            "world_create" => {
                let mode = word(2);
                let name = if first.is_empty() {
                    "New world"
                } else {
                    &first
                };
                let level = LEVELS.iter().position(|l| *l == word(3));
                let folder = files::free(&self.saves(), name);
                self.open.clone_from(&folder);
                self.tell("loading", name);
                asks.push(Ask::Create(Box::new(Create {
                    folder,
                    name: name.into(),
                    seed: seed(&word(6)),
                    creative: mode == "Creative",
                    hardcore: mode == "Hardcore",
                    difficulty: level.unwrap_or(2),
                    kind: match &*word(4) {
                        "flat" => "flat",
                        "largeBiomes" => "large_biomes",
                        "amplified" => "amplified",
                        _ => "normal",
                    }
                    .into(),
                    structures: ask[7] == true,
                    chest: ask[8] == true,
                    cheats: ask[9] == true,
                    flat: (word(4) == "flat").then(|| Maker::read(&word(5)).flat()),
                    rules: maker::rules(&word(10)),
                })));
            }
            "maker_open" => {
                let maker = (first == "flat").then(|| Maker::read(&word(2)));
                self.tell("maker", maker.as_ref().map_or(json!({}), Maker::view));
                self.maker = maker;
            }
            name if name.starts_with("maker_") => {
                if let Some(maker) = &mut self.maker {
                    let code = maker.change(name, number(1).max(0.) as usize, number(2));
                    let view = maker.view();
                    self.tell("maker", view);
                    self.view(json!({"set": {"c_code": code}}));
                }
            }
            "shot_copy" => {
                let read = std::fs::read(&first).map_err(|e| e.to_string());
                let read = read.and_then(|f| image::load_from_memory(&f).map_err(|e| e.to_string()));
                match read {
                    Ok(picture) => copy(picture.into_rgba8(), asks),
                    Err(problem) => {
                        log::error!("Could not read a screenshot to copy it. {problem}");
                        self.say("The picture couldn't be copied.");
                    }
                }
            }
            "chat_picture" => {
                let all = ask.as_array().into_iter().flatten().skip(1);
                let all: Vec<_> = all.filter_map(|m| Some(m.as_str()?.to_owned())).collect();
                match &self.letters {
                    Some(letters) => copy(paper::draw(&all, letters), asks),
                    None => self.say("The picture couldn't be copied."),
                }
            }
            "world_rename" => {
                let to = word(2);
                let world = self.saves().join(&first);
                if !to.is_empty() && !self.did(files::rename(&world, &to)) {
                    return;
                }
                asks.push(Ask::News);
            }
            "world_delete" | "world_erase" => {
                self.delete(&first, word(0) == "world_erase");
                asks.push(Ask::News);
            }
            "world_restore" => {
                let back = files::restore(&self.game, &first);
                if let Ok(name) = &back {
                    self.say(format!("{name} is back."));
                }
                self.did(back);
                asks.push(Ask::News);
            }
            "trash_erase" => {
                let game = self.game.clone();
                self.aside(move || files::erase(&game, &first));
            }
            "trash_folder" => self.show(self.game.join(files::TRASH)),
            "world_folder" => self.show(self.saves().join(&first)),
            "packs_folder" => self.show(self.game.join("resourcepacks")),
            "shots_folder" => self.show(self.game.join("screenshots")),
            "world_copy" => {
                let saves = self.saves();
                self.say("Copying the world.");
                self.aside(move || files::copy(&saves, &first));
            }
            "world_backup" => {
                let game = self.game.clone();
                self.say("Backing up the world.");
                self.aside(move || files::backup(&game, &first));
            }
            "server_join" => self.join(&first, asks),
            "servers_check" => asks.push(Ask::Check),
            name if name.starts_with("server_") => self.server(name, ask, &first, number(1), asks),
            "key_put" => asks.push(bind(&first, &key_name(number(2) as i32))),
            "key_listen" => {
                self.listening.clone_from(&first);
                self.tell("listening", first);
            }
            "key_reset" => {
                let usual = self.keys.iter().find(|k| k.id == first);
                asks.extend(usual.map(|k| bind(&k.id, &k.usual)));
            }
            "keys_reset" => {
                let changed = self.keys.iter().filter(|k| k.key != k.usual);
                asks.extend(changed.map(|k| bind(&k.id, &k.usual)));
                self.say("The keys are back to how they came.");
            }
            "pack_use" | "pack_move" => {
                let at = self.packs.iter().position(|p| *p == first);
                if word(0) == "pack_use" {
                    self.packs.retain(|p| *p != first);
                    if ask[2] == true {
                        self.packs.push(first);
                    }
                } else if let Some(at) = at {
                    let to = at as i64 + number(2) as i64;
                    if (0..self.packs.len() as i64).contains(&to) {
                        let pack = self.packs.remove(at);
                        self.packs.insert(to as usize, pack);
                    }
                }
                asks.push(Ask::Option(
                    "resourcePacks".into(),
                    json!(self.packs).to_string(),
                ));
            }
            "language_use" => asks.push(Ask::Option("lang".into(), first)),
            "here_level" if LEVELS.contains(&&*first) => {
                asks.push(Ask::Level(first.to_lowercase()))
            }
            "here_rule" => {
                if let Some(&(id, _, [off, on])) = RULES.iter().find(|r| r.0 == first) {
                    asks.push(Ask::Rule(id, if ask[2] == true { on } else { off }));
                }
            }
            "here_packs" => asks.push(Ask::Packs(allowed(&first))),
            "here_open" => asks.push(Ask::Open),
            "here_delete" => {
                if !self.open.is_empty() {
                    self.leaving = Some((self.open.clone(), ask[1] == true));
                    answer.quit = true;
                }
            }
            name if name.starts_with("profile_") => asks.push(Ask::Profile(ask.to_string())),
            "progress_check" => asks.push(Ask::Screen("progress")),
            // Only the other game's menu has these.
            "home_view" | "home_sounds" | "dropped" => {}
            other => {
                log::warn!("Kestrel's menu asked for {other}, which isn't there yet.");
                self.say("That isn't in Kestrel for 26.4.1 yet.");
            }
        }
    }
    fn did<T>(&mut self, done: Result<T, String>) -> bool {
        if let Err(problem) = &done {
            log::error!("Could not finish with a world's files. {problem}");
            self.say("That didn't work. Another program may use the world.");
        }
        done.is_ok()
    }
    fn show(&mut self, folder: PathBuf) {
        let shown =
            std::fs::create_dir_all(&folder).and_then(|()| kestrel_store::open_path(&folder));
        if let Err(problem) = shown {
            log::error!("Could not open {}. {problem}", folder.display());
            self.say("The folder couldn't be opened.");
        }
    }
    fn delete(&mut self, world: &str, whole: bool) {
        let gone = files::delete(&self.game, world);
        if let Ok((to, name)) = &gone {
            if whole {
                let (game, to) = (self.game.clone(), to.clone());
                self.aside(move || files::erase(&game, &to));
            } else {
                self.say(format!("{name} was deleted."));
                self.tell("undo", to.clone());
            }
        }
        self.did(gone);
    }
    fn play(&mut self, folder: &str, asks: &mut Vec<Ask>) {
        let Some(world) = self.worlds.iter().find(|w| w.folder == folder) else {
            return;
        };
        let name = world.name.clone();
        self.open = folder.into();
        self.tell("loading", name);
        asks.push(Ask::Play(folder.into()));
    }
    pub fn join(&mut self, address: &str, asks: &mut Vec<Ask>) {
        let known = self.servers.iter().find(|s| s.address == address);
        let name = known.map_or(address, |s| &s.name).to_string();
        self.open.clear();
        self.tell("loading", name.clone());
        asks.push(Ask::Join {
            name,
            address: address.into(),
        });
    }
    fn server(&mut self, what: &str, ask: &Value, first: &str, at: f64, asks: &mut Vec<Ask>) {
        let text = |at: usize| ask[at].as_str().unwrap_or_default().trim().to_string();
        let at = at.max(0.) as usize;
        match what {
            "server_add" if !first.is_empty() => {
                self.servers.push(Server {
                    name: first.into(),
                    address: first.into(),
                    packs: None,
                    state: None,
                });
                self.say(format!("Saved {first}."));
            }
            "server_restore" => {
                if let Some((at, server)) = self.gone.take() {
                    self.servers.insert(at.min(self.servers.len()), server);
                }
            }
            _ if at >= self.servers.len() => return,
            "server_remove" => {
                let server = self.servers.remove(at);
                self.say(format!("Removed {}.", server.name));
                self.tell("undo", "server");
                self.gone = Some((at, server));
            }
            "server_edit" => {
                let [name, address] = [text(2), text(3)];
                let server = &mut self.servers[at];
                if !name.is_empty() {
                    server.name = name;
                }
                if !address.is_empty() {
                    server.address = address;
                }
            }
            "server_packs" => self.servers[at].packs = allowed(&text(2)),
            "server_move" => {
                let to = at as i64 + ask[2].as_f64().unwrap_or(0.) as i64;
                if (0..self.servers.len() as i64).contains(&to) {
                    self.servers.swap(at, to as usize);
                }
            }
            _ => {
                self.say("That isn't in Kestrel for 26.4.1 yet.");
                return;
            }
        }
        asks.push(Ask::Servers(self.servers.clone()));
    }
}
fn packs(allowed: Option<bool>) -> &'static str {
    allowed.map_or("Ask", |a| if a { "Always" } else { "Never" })
}
fn allowed(word: &str) -> Option<bool> {
    (word != "Ask").then_some(word == "Always")
}
fn copy(picture: image::RgbaImage, asks: &mut Vec<Ask>) {
    let size = [picture.width() as usize, picture.height() as usize];
    asks.push(Ask::Picture(size, picture.into_raw()));
}
fn bind(id: &str, key: &str) -> Ask {
    Ask::Option(format!("key_{id}"), key.into())
}
/// Looks come from anyone, so they only get pictures of the pack.
pub fn pack_picture(name: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_./-".contains(c);
    let good = !name.is_empty() && name.len() <= 120 && name.chars().all(plain);
    (good && !name.contains("..")).then(|| format!("textures/{name}.png"))
}
/// Words are a seed too, the way Java makes a number of them.
fn seed(text: &str) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    let words = || {
        let units = text.encode_utf16();
        let sum = |n: i32, c: u16| n.wrapping_mul(31).wrapping_add(c.into());
        units.fold(0, sum).into()
    };
    Some(text.parse().unwrap_or_else(|_| words()))
}
/// Deleted worlds stay this long.
pub const KEPT: i64 = 30 * DAY;
pub const ONE_DAY: i64 = DAY;

pub fn is_below(folder: &Path, id: &str) -> bool {
    let plain = Path::new(id).components().count() == 1 && !id.contains(['/', '\\', ':']);
    plain && id != ".." && id != "." && folder.join(id).is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_go_to_the_game_and_come_back() {
        let file = "enableVsync:true\nfov:0.5\nguiScale:3\nrenderDistance:12\nchatWidth:1.0\n\
                    renderClouds:\"fast\"\nmouseSensitivity:0.5\n";
        let all = options_news(file);
        assert_eq!(all["vsync"], true);
        assert_eq!(all["fov"], 90.);
        assert_eq!(all["gui"], "Large");
        assert_eq!(all["old_clouds"], "Fast");
        assert_eq!(all["chat_width"], 320.);
        for line in file.lines() {
            let (key, value) = line.split_once(':').unwrap();
            let ours = OPTIONS.iter().find(|o| o.1 == key).unwrap().0;
            let (to, back) = option_ask(ours, &all[ours]).unwrap();
            assert_eq!(to, key);
            let value = value.trim_matches('"');
            let same = back.parse::<f64>().ok() == value.parse().ok();
            assert!(
                same && (back == value || value.contains('.')),
                "{line}: {back}"
            );
        }
        assert_eq!(option_ask("touch", &json!(true)), None);
    }

    #[test]
    fn options_of_1_8_9_are_taken_over_once() {
        let old = "fullscreen:true\nfov:0.65\nao:0\nrenderClouds:false\nfancyGraphics:false\n\
                   lang:en_US\nkey_key.jump:57\nkey_key.attack:-100\nkey_key.streamToggleMic:0\n\
                   key_Quick menu:54\nresourcePacks:[\"a\"]\nstreamKbps:0.5\nguiScale:2\n";
        let now = "version:5141\nfullscreen:false\nfov:0.0\nmainHand:\"right\"\n\
                   key_key.jump:key.keyboard.j\n";
        let all = "version:5141\nfullscreen:true\nfov:0.65\nmainHand:\"right\"\n\
                   key_key.jump:key.keyboard.space\nao:false\nrenderClouds:\"false\"\n\
                   graphicsPreset:\"fast\"\nlang:en_us\nkey_key.attack:key.mouse.left\nguiScale:2\n";
        assert_eq!(taken_over(old, now), all);

        let dir = tempfile::tempdir().unwrap();
        let [game, newer] = ["game", "26.4.1"].map(|n| dir.path().join(n));
        for (folder, text) in [(&game, old), (&newer, now)] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("options.txt"), text).unwrap();
        }
        let own = newer.join("options.txt");
        take_over(&newer);
        assert_eq!(std::fs::read_to_string(&own).unwrap(), all);
        std::fs::write(&own, now).unwrap();
        take_over(&newer);
        assert_eq!(std::fs::read_to_string(&own).unwrap(), now);
        assert_eq!(std::fs::read_to_string(game.join("options.txt")).unwrap(), old);
    }

    #[test]
    fn keys_have_the_same_number_both_ways() {
        for (name, code) in KEYS {
            let name = format!("key.keyboard.{name}");
            assert_eq!(key_name(*code), name);
            assert_eq!(key_code(&name), *code);
        }
        for name in ["key.mouse.left", "key.mouse.middle", "key.mouse.4"] {
            assert_eq!(key_name(key_code(name)), name);
        }
        assert_eq!(key_code("key.keyboard.unknown"), 0);
        assert_eq!(key_name(0), "key.keyboard.unknown");
        assert_eq!(key_label("key.keyboard.left.shift"), "Left Shift");
        assert_eq!(key_label("key.keyboard.w"), "W");
    }

    #[test]
    fn looks_get_only_pictures_and_words_are_seeds() {
        assert!(pack_picture("gui/title/background").is_some());
        for bad in ["", "../secret", "C:/x", "a\\b", "a/../b"] {
            assert_eq!(pack_picture(bad), None);
        }
        assert_eq!(seed(""), None);
        assert_eq!(seed("-7"), Some(-7));
        assert_eq!(seed("hello"), Some(99_162_322));
    }
}
