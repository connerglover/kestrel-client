//! Sparrow's menu, HUD and plugins, driven by the official game.
use crate::{
    accounts::{self, Accounts},
    arrange::{Arrange, Looks, Own, What, examples, mods},
    block::Block,
    book::{self, Book, Then},
    card,
    chat::Look as Said,
    compare::Compare,
    discord::Discord,
    facts,
    far::Far,
    ground::Ground,
    media::Media,
    pad::{Pad, Side},
    plain::{Plain, Sight},
    profiles::Profiles,
    share::{self, FORMAT, Share},
    speed::{From, Speed},
    stats::Seen,
    voice::Voice,
    widgets::{self, Extra, Session},
    world::{Look, World},
};
use kestrel_editor::{Out, Stage};
use kestrel_interface::{Ui, Value, clock, flight};
use kestrel_overlay::{
    Ask, Hud, Info, Keys, Menu, Options, Shown, Status,
    hud::{self, Drawn, Gui},
    letters::{FAMILY, Letters},
    menu::{self, chosen_theme},
    pads,
};
use kestrel_plugins::{
    About, Choices, Kind, Plugins, Row,
    about::{self, CHANGES, Found, PAUSE},
    choices::{self, THEME},
    live::{
        self, Act, Around, Block as Seeing, Extra as More, FRAMES, Frames, Game, Got, Heard, Land,
        Named, SETTINGS, Sky as SkyBlock, Text, Wire,
    },
    panel,
};
use kestrel_render::Part;
use kestrel_store::{
    cosmetics,
    machine::{Line, Machine, Mine},
};
use serde_json::json;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Weak, mpsc},
    time::{Duration, Instant, SystemTime},
};

// What the add-on should do after a frame.
const RESUME: i32 = 1;
const QUIT: i32 = 2;
const RESPAWN: i32 = 8;
/// The player chose a look that Sparrow draws.
const WORLD: i32 = 16;
/// Sparrow draws the blocks of Minecraft's own picture.
const FLAT: i32 = 2048;
/// Requests follow in the block, as a JSON list of names and values.
const ASKS: i32 = 32;
/// Letters go into a text field.
const TYPING: i32 = 64;
/// The player is changing the menus or the HUD.
const EDITING: i32 = 128;
/// The theme has a look for what opens while playing.
const VIEWS: i32 = 256;
/// The player wants Minecraft's own menus.
const FAMILIAR: i32 = 512;
/// Nothing of the HUD shows behind this menu.
const CLEAR: i32 = 1024;
/// What `mark` gets when a frame is over.
const OVER: i32 = 100;
/// The same, for a frame that showed the HUD as it was drawn before.
const PLAYED: i32 = 101;
// What `tell` answers.
const HIDE: i32 = 1;
const USE: i32 = 2;
/// Bring changed looks up to date. Answers what went wrong.
fn refresh(looks: &Looks) -> Vec<String> {
    let all = [hud::FILE, menu::FILE];
    all.into_iter()
        .filter_map(|f| looks.update(f).err())
        .collect()
}
/// Shows players how to make a widget.
const EXAMPLE: &str = include_str!("../../../plugins/extra/counter.rs");
const FAMILIAR_SETTING: &str = "mc_menus";

pub struct Host {
    pub share: Share,
    options: Options,
    /// The game runs without plugins, so it also draws its own HUD.
    safe: bool,
    letters: Letters,
    /// Pictures of the resource pack that the add-on was asked for.
    asked: BTreeSet<Rc<str>>,
    /// Whether the HUD and the menu have the font made of `letters`.
    spelled: bool,
    /// Which options the looks of the HUD are from.
    styled: u64,
    menu: Menu,
    /// Whether something of the game's is open, such as a chest or the chat.
    viewing: bool,
    hud: Hud,
    plugins: Plugins,
    choices: Choices,
    /// Plugins that the player added.
    added: BTreeSet<String>,
    /// All plugins, whenever a file of the player's own changed.
    renewed: (Arc<()>, mpsc::Receiver<Found>),
    /// A plugin's setting that takes the next key.
    listening: Option<String>,
    /// The world before the graphics changed.
    compare: Compare,
    again: bool,
    /// The file of the player's own picture on the HUD.
    pictured: String,
    discord: Discord,
    /// The keys that were down in the last frame.
    pushed: BTreeSet<i32>,
    /// The plugin whose screen should open, and when its key went down.
    opening: Option<(String, f64)>,
    /// How wide the pictures are that SkyBlock plugins draw now.
    drawn: [Option<f64>; kestrel_sky::DRAWN.len()],
    /// The colors of plugins before all of them followed the theme, for Undo.
    colors: Vec<(String, String, serde_json::Value)>,
    /// What the HUD shows, until the plugins say something new.
    shown: Shown,
    /// What the game said last about its own HUD.
    told: serde_json::Value,
    start: Instant,
    /// Whether the menu was open in the last frame.
    open: bool,
    looks: Looks,
    /// The launcher's profiles, if it started this game.
    profiles: Option<Profiles>,
    /// All plugins, also when none of them run in this game.
    known: Vec<About>,
    /// Which options the list of profiles was made with.
    listed: u64,
    /// How the main menu should be, and where its camera stands, as the game last heard.
    staged: (Vec<serde_json::Value>, String),
    /// Where shader packs are.
    shaders: PathBuf,
    /// The HUD or the menus, while the player changes them.
    arrange: Option<Arrange>,
    laid: Laid,
    world: Option<World>,
    /// The height that the world starts at, which later versions have below 0.
    pub floor: i32,
    /// The same for Minecraft's own picture. There is only one of them.
    plain: Option<Plain>,
    /// The same in the game's own OpenGL. Outside, whether that was tried, and inside,
    /// whether the driver can do it.
    ground: Option<Option<Ground>>,
    /// Which of the two draws.
    grounded: bool,
    /// What lies beyond, for both.
    far: Far,
    /// The world the game just drew, until the hand is there too.
    look: Option<(Look, [u32; 2])>,
    book: Book,
    /// What the plugins for Hypixel SkyBlock do. The game speaks to it itself.
    pub sky: kestrel_sky::Sky,
    /// The rows of those plugins without what it adds.
    sky_rows: HashMap<String, Vec<Row>>,
    card: card::Watch,
    media: Media,
    voice: Voice,
    pad: Pad,
    /// Keys of plugins that the controller holds.
    pad_keys: Vec<i32>,
    /// The player listens to something else, so the game holds back its music.
    quiet: bool,
    /// When the HUD last got to know what plays.
    heard: f64,
    session: Session,
    /// The widgets before the last one went, and its plugin, for Undo. The first says
    /// whether they are the main menu's.
    removed: Option<(bool, widgets::List, Option<String>)>,
    /// The game as it was last seen.
    seen: Game,
    /// What the items are called that came into the inventory lately.
    names: [Named; GOT],
    /// Whether the pause menu shows.
    paused: bool,
    /// Those of the launcher. Without one, the game has only the player it started with.
    accounts: Option<Accounts>,
    /// The main menu shows.
    homely: bool,
    /// When the last frame came, how many there were and how long each took.
    last: Option<Instant>,
    frames: i32,
    /// When a frame was last measured on the card.
    carded: f64,
    times: [f32; FRAMES],
    speed: Speed,
    /// The folder the game plays in.
    game: PathBuf,
    /// What became of the files that were dropped on the window.
    dropped: (mpsc::Sender<Added>, mpsc::Receiver<Added>),
    /// The options that the measured times belong to.
    timed: u64,
    /// The display's size and how often it shows a picture.
    screen: [u32; 3],
    /// The game's window.
    size: [u32; 2],
    /// Where recordings go.
    home: PathBuf,
}

/// What the launcher passed on.
/// The Minecraft that this library is made for.
const GAME: &str = about::GAMES[if cfg!(feature = "opengl") { 0 } else { 1 }];
/// The plugins for it.
fn gather(own: &Path, added: &Path) -> Found {
    let mut found = about::gather(own, added);
    found.all.retain(|p| p.0.suits(GAME));
    found.all.iter_mut().for_each(|p| p.0.fit(GAME));
    found
}

/// Send the plugins again whenever one of the player's own files changes. Ends
/// with whoever holds the other end of `alive`.
fn watch_plugins(
    own: PathBuf,
    added: PathBuf,
    mut last: Vec<(PathBuf, Option<SystemTime>, u64)>,
    alive: Weak<()>,
) -> mpsc::Receiver<Found> {
    let (send, new) = mpsc::channel();
    let watch = move || {
        while alive.upgrade().is_some() {
            std::thread::sleep(Duration::from_millis(500));
            let now = about::stamp(&added);
            if now == last {
                continue;
            }
            last = now;
            if send.send(gather(&own, &added)).is_err() {
                return;
            }
        }
    };
    // Without the thread, new files show after a restart.
    let named = std::thread::Builder::new().name("kestrel-plugin-files".into());
    let _ = named.spawn(watch);
    new
}

/// What to say about a dropped file, and which kind it was.
type Added = Result<(String, &'static str), String>;
struct Launch {
    /// Where it keeps plugins and choices.
    home: PathBuf,
    profile: u64,
    /// The profile's own files.
    own: Option<PathBuf>,
    /// Without plugins, for this game only.
    safe: bool,
}
fn launcher() -> Option<Launch> {
    let file = PathBuf::from(std::env::var_os("KESTREL_LAUNCH")?);
    let details = std::fs::read(&file).unwrap_or_default();
    let details: serde_json::Value = serde_json::from_slice(&details).unwrap_or_default();
    let profile = &details["profile"];
    Some(Launch {
        home: file.parent()?.into(),
        profile: profile["id"].as_u64().unwrap_or(0),
        own: profile["folder"].as_str().map(Into::into),
        safe: details["safe"] == true,
    })
}

fn long<T: Wire>() -> usize {
    let mut length = 0;
    T::EMPTY.put(&mut |b| length += b.len());
    length
}
/// The game as the add-on wrote it down. Settings are filled in for each plugin,
/// and Sparrow itself knows everything after `aim`.
fn game(block: &mut Block) -> Result<Game, String> {
    let own = SETTINGS * 5;
    // Counted from the front, because new groups are added at the end.
    let known = long::<live::Always>()
        + long::<live::Keys>()
        + long::<live::Player>()
        + long::<live::Items>()
        + long::<live::World>()
        + long::<live::Server>()
        + long::<live::Fight>()
        + long::<live::Aim>();
    let whole = long::<Game>();
    let mut bytes = vec![0; own];
    bytes.extend_from_slice(block.bytes(known)?);
    bytes.resize(whole, 0);
    Ok(Game::take(&mut &bytes[..]))
}

fn facing(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.).round() as i32).rem_euclid(4) as usize]
}

/// Give the items in these lines their names, and rare ones their color.
fn name(rows: &mut [Row], names: &[Named], shown: bool, colored: bool) {
    for row in rows {
        if let Row::Item {
            id,
            kind,
            unit,
            tint,
            ..
        } = row
            && let Some(known) = names.iter().find(|n| (n.id, n.kind) == (*id, *kind))
        {
            if shown && unit.is_empty() {
                *unit = known.name.str().into();
            }
            *tint = (colored && known.color != 0xffffff).then_some(known.color);
        }
    }
}

/// The plugin whose lines are the player's own words.
const OWN_TEXT: &str = "own_text";
/// The one that lists what came into the inventory, and how many names of it the game sends.
const PICKUPS: &str = "pickups";
const GOT: usize = 16;
/// The one with numbers that only the game knows.
const STATISTICS: &str = "statistics";
/// The plugin that shows what plays. Only the theme gets to know that.
const NOW_PLAYING: &str = "now_playing";
/// How long the key for a plugin's screen waits for the menu, in seconds.
const OPENING: f64 = 0.5;
/// Seconds from one picture of the HUD to the next, at least.
const HUD_PACE: f64 = 1. / 125.;
/// The HUD as it was drawn last.
#[derive(Default)]
struct Laid {
    at: f64,
    dpi: f32,
    /// Something on it shows what is behind, so it has to be drawn in every frame.
    glass: bool,
    /// It changed since.
    old: bool,
}
/// The add-on adds this to the key that opens the quick menu.
const QUICK_KEY: i32 = 1 << 20;

/// Names for the key codes the game's window library uses.
fn key_name(code: i32) -> Option<&'static str> {
    Some(match code {
        1 => "escape",
        14 => "backspace",
        15 => "tab",
        28 | 156 => "enter",
        57 => "space",
        199 => "home",
        200 => "arrowup",
        203 => "arrowleft",
        205 => "arrowright",
        207 => "end",
        208 => "arrowdown",
        201 => "pageup",
        209 => "pagedown",
        211 => "delete",
        _ => return None,
    })
}

/// Letters and signs that do something together with Ctrl, or in the editor.
fn letter_name(code: i32) -> Option<&'static str> {
    const ROWS: [(i32, &str); 4] = [
        (2, "1234567890-="),
        (16, "qwertyuiop[]"),
        (30, "asdfghjkl"),
        (43, "\\zxcvbnm"),
    ];
    ROWS.iter().find_map(|(first, keys)| {
        let at = usize::try_from(code - first).ok()?;
        keys.get(at..=at)
    })
}

/// Tell the add-on what to draw into the picture. Each takes twelve numbers.
/// Stand-ins for parts of the HUD that have nothing to show right now, so that
/// the player can move them too. `some` are those that only appear for a moment.
fn sample(game: &Value, some: bool) -> Value {
    let Value::Map(now) = game else {
        return game.clone();
    };
    let words = |text: &str, wide: u32| json!({"runs": [{"text": text, "color": "#ffffff"}], "wide": wide, "left": 1, "part": 0.6, "fill": 110});
    let mut board = words("Scoreboard", 60);
    board["full"] = 80.into();
    board["thin"] = 60.into();
    board["rows"] = (1..=3)
        .rev()
        .map(|n| {
            let mut row = words(&format!("Line {n}"), 32);
            row["points"] = n.to_string().into();
            row
        })
        .collect();
    // Ten full signs, from either side, with where they are in the game's picture.
    let signs = |from: i32, by: i32, y: i32, parts: &[i32]| -> Vec<_> {
        let one = |i| json!({"x": from + i * by, "y": y, "has": 2, "kind": "", "parts": parts});
        (0..10).map(one).collect()
    };
    let all = [
        ("item_name", words("Name of the item", 86)),
        ("action", words("Message above the hotbar", 126)),
        ("boss", words("Boss", 24)),
        (
            "title",
            json!({"title": words("Title", 26), "below": words("Subtitle", 40), "left": 1}),
        ),
        ("board", board),
        ("hotbar", json!({"slot": 0})),
        (
            "health",
            json!({"value": 20, "extra": 0, "state": "", "down": 0, "blink": false, "icons": signs(0, 8, 0, &[16, 52])}),
        ),
        (
            "armor",
            json!({"value": 20, "icons": signs(0, 8, -10, &[34])}),
        ),
        (
            "food",
            json!({"value": 20, "hungry": false, "icons": signs(173, -8, 0, &[16, 52])}),
        ),
        (
            "air",
            json!({"value": 1, "icons": signs(173, -8, -10, &[16])}),
        ),
        (
            "experience",
            json!({"level": 7, "part": 0.6, "fill": 110, "wide": 6}),
        ),
    ];
    let mut map = (**now).clone();
    let brief = ["item_name", "action", "boss", "title", "air"];
    for (name, stand_in) in all {
        if !some && brief.contains(&name) {
            continue;
        }
        map.entry(name.to_string())
            .or_insert_with(|| menu::value(&stand_in));
    }
    Value::Map(Rc::new(map))
}

fn put_pictures(block: &mut Block, all: &[Drawn]) {
    let room = block.left().saturating_sub(4) / 52;
    block.put_int(all.len().min(room) as i32);
    for p in all.iter().take(room) {
        let (what, left) = p.what.numbers();
        what.iter().for_each(|n| block.put_int(*n));
        block.put_num(left);
        p.at.iter().chain(&p.clip).for_each(|n| block.put_num(*n));
        block.put_num(p.turn);
    }
}
/// What Discord says about SkyBlock, once the player chose something.
fn on_skyblock(sky: &SkyBlock, what: &str) -> Option<String> {
    let text = match what {
        "Place" => {
            let mut place = [sky.area.str(), sky.island.str()].into_iter();
            place.find(|p| !p.is_empty())?.to_string()
        }
        "Purse" => format!("{} coins", kestrel_sky::text::short(sky.purse)),
        "Slayer" => sky.slayer.str().to_string(),
        _ => return None,
    };
    (sky.on != 0 && !text.is_empty()).then(|| format!("SkyBlock, {text}"))
}
/// Pictures of the resource pack that a look needs, except for those it asked for before.
fn wanted(ui: &mut Ui, asked: &mut BTreeSet<Rc<str>>) -> Vec<Rc<str>> {
    let all = std::mem::take(&mut ui.wanted).into_iter();
    all.filter(|n| asked.insert(n.clone())).collect()
}

impl Host {
    pub fn open(share: Share, block: &mut Block) -> Result<Self, String> {
        let (addon, game) = (block.text()?, block.text()?);
        let (addon, game) = (Path::new(&addon), Path::new(&game));
        let screen = [block.int()?, block.int()?, block.int()?].map(|n| n.clamp(0, 32768) as u32);
        let far = Far::new(&share.device);
        let launch = launcher().unwrap_or_else(|| Launch {
            home: game.into(),
            profile: 0,
            own: None,
            safe: false,
        });
        let home = &launch.home;
        let looks = Looks::new(chosen_theme(), launch.own.as_deref().unwrap_or(home));
        let file = launch.own.as_deref().unwrap_or(game);
        let file = file.join("kestrel-options.json");
        let shaders = game.join("shaders");
        let (mut options, notice) = Options::open_with(&file, &shaders, 70.)?;
        options.knows(FAMILIAR_SETTING);
        options.owns(cosmetics::owned(home));
        if cfg!(windows) {
            options.knows("raw_mouse");
        }
        let mut notices: Vec<_> = notice.into_iter().collect();
        notices.extend(refresh(&looks));
        let (d, q) = (&share.device, &share.queue);
        let mut menu = Menu::new(d, q, FORMAT, looks.folder(menu::FILE), &options)?;
        let hud = Hud::new(d, q, FORMAT, looks.folder(hud::FILE))?;
        if !hud.problem.is_empty() {
            notices.push(hud.problem.clone());
        }
        let (own, added) = (addon.join("plugins"), home.join("plugins"));
        let files = about::stamp(&added);
        let found = gather(&own, &added);
        notices.extend(found.problems);
        let (choices, problem) = Choices::open(&home.join(choices::FILE), launch.profile);
        notices.extend(problem);
        let known = found.all.iter().map(|p| p.0.clone()).collect();
        let run = if launch.safe { Vec::new() } else { found.all };
        let alive = Arc::new(());
        let renewed = watch_plugins(own, added, files, Arc::downgrade(&alive));
        let mut plugins = Plugins::new(run)?;
        notices.extend(plugins.choose(&choices));
        if !notices.is_empty() {
            menu.say(notices.join(" "));
        }
        let fonts = hud.fonts();
        menu.fact(
            "fonts",
            fonts
                .iter()
                .map(|f| Value::map([("name", f.as_str().into())]))
                .collect(),
        );
        menu.fact("safe", launch.safe.into());
        let started = launch.own.is_some();
        let mut problems = Vec::new();
        let mut book = Book::open(home, game, &mut problems);
        book.says.settle(plugins.all(), &choices);
        if !problems.is_empty() {
            menu.say(problems.join(" "));
        }
        let profiles = started.then(|| Profiles::open(home, game, launch.profile));
        let mut host = Self {
            share,
            options,
            safe: launch.safe,
            letters: Letters::default(),
            asked: BTreeSet::new(),
            spelled: true,
            styled: u64::MAX,
            menu,
            viewing: false,
            hud,
            plugins,
            choices,
            added: found.added,
            renewed: (alive, renewed),
            listening: None,
            compare: Compare::default(),
            again: false,
            pictured: String::new(),
            discord: Discord::default(),
            pushed: BTreeSet::new(),
            opening: None,
            drawn: Default::default(),
            colors: Vec::new(),
            shown: Shown::default(),
            told: serde_json::Value::Null,
            start: Instant::now(),
            open: false,
            looks,
            profiles: profiles.flatten(),
            known,
            listed: 0,
            staged: Default::default(),
            shaders,
            arrange: None,
            laid: Laid::default(),
            world: None,
            floor: 0,
            plain: None,
            ground: None,
            grounded: false,
            far,
            look: None,
            book,
            card: card::Watch::default(),
            media: Media::default(),
            voice: Voice::default(),
            pad: Pad::default(),
            pad_keys: Vec::new(),
            quiet: false,
            heard: 0.,
            session: Session::default(),
            removed: None,
            seen: Game::default(),
            names: Wire::EMPTY,
            paused: false,
            accounts: started.then(|| Accounts::open(home)),
            homely: false,
            last: None,
            frames: 0,
            carded: 0.,
            times: [0.; FRAMES],
            speed: Speed::default(),
            game: game.into(),
            dropped: mpsc::channel(),
            timed: 0,
            screen,
            size: [0; 2],
            sky: kestrel_sky::Sky::new(home),
            sky_rows: HashMap::new(),
            home: home.clone(),
        };
        host.timed = host.options.revision;
        host.watch_card();
        host.set_replays();
        host.choose_sky();
        // The game may start inside of a server, before any menu asks for them.
        host.set_options();
        Ok(host)
    }
    fn spell(&mut self) {
        if !std::mem::replace(&mut self.spelled, true) {
            let fonts = self.letters.fonts();
            self.menu.letters(fonts.clone());
            self.hud.letters(fonts);
        }
    }
    /// Whether a widget is in the pause menu or the main menu, and that menu shows.
    fn shows(&self, widget: &str) -> bool {
        let there = widgets::has(self.options.widgets(self.homely), widget);
        (self.paused || self.homely) && !self.familiar() && there
    }
    /// Ask about the graphics card only while something shows it.
    fn watch_card(&mut self) {
        let reads = |a: &About| a.reads.iter().any(|r| r == "card") && self.choices.on(a);
        let wanted = self.plugins.all().any(reads) || self.shows("computer");
        self.card.want(wanted, || self.share.card.clone());
    }

    /// Every change a plugin can ask for, in the order that `hud` counts them.
    pub fn change_names(&self) -> String {
        let names: Vec<_> = CHANGES.iter().map(|c| c.0).collect();
        names.join(",")
    }
    /// Do some work of Sparrow's that counts as this part of the frame.
    pub fn under<T>(&mut self, part: Part, work: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.share.mark(part);
        let done = work(self);
        self.share.mark(before);
        done
    }
    /// The game says which picture it draws into, or -1 if that could be any.
    pub fn target(&mut self, frame: i32) {
        self.share.draws_into(u32::try_from(frame).ok());
    }
    /// The game says what it does next, or that a frame is over.
    pub fn mark(&mut self, what: i32) {
        if let Some(part) = Part::read(what) {
            self.share.mark(part);
        } else if what == OVER {
            self.over();
        } else if what == PLAYED {
            self.speed.plays();
            self.over();
        }
    }
    fn over(&mut self) {
        self.time();
        let now = self.start.elapsed().as_secs_f64();
        // A few frames are enough for the card.
        let next = now - self.carded >= 1. / 15.;
        if next {
            self.carded = now;
        }
        let (frame, times) = self.share.frame(next);
        // After a change, what was measured before says nothing.
        if self.timed != self.options.revision && !self.open {
            self.options.ease(Default::default());
            self.timed = self.options.revision;
            self.speed.forget();
        }
        self.speed.stale = self.timed != self.options.revision;
        if self.open {
            self.speed.stops();
        }
        if let Some(world) = &self.world {
            self.speed.drew(world.counts());
        }
        if let Some(plain) = &self.plain {
            self.speed.drew(plain.counts());
        }
        if let Some(Some(ground)) = self.ground.as_ref().filter(|_| self.grounded) {
            let (sections, [draws, quads]) = ground.counts();
            let triangles = quads * 2;
            self.speed
                .drew(([sections, 0], kestrel_render::Drawn { draws, triangles }));
        }
        if let Some(said) = self.speed.over(now, frame, times) {
            self.book.over(now, said);
        }
        let [game, own] = self.share.answers();
        for (from, all) in [(From::Game, game), (From::Sparrow, own)] {
            for (frame, times) in all {
                self.speed.card(frame, from, times);
            }
        }
        if !self.open
            && let Some(new) = self.speed.adapt(now, &self.options)
        {
            self.options.ease(new);
            self.timed = self.options.revision;
        }
    }
    fn machine(&self) -> Machine {
        let card = self.share.card.as_ref();
        let [w, h, hz] = self.screen;
        let threads = std::thread::available_parallelism();
        Machine {
            gpu: card.map_or("Your graphics card".into(), |c| c.name.clone()),
            strong: self.share.strong,
            memory: card.map_or(0., |c| c.whole),
            size: [w, h],
            hz,
            threads: threads.map_or(4, usize::from),
        }
    }
    /// What the settings that matter for speed are now.
    fn speeds(&self) -> Mine {
        let o = &self.options;
        Mine {
            look: (o.look_id().into(), o.label()),
            chunks: o.num("view") as u32,
            frames: o.num("max_fps") as u32,
            wait: o.on("vsync"),
            adaptive: o.on("adaptive"),
            fast: self.speed.fits(self.screen[2], o),
            busy: self.speed.busy(self.screen[2]),
        }
    }
    /// Show the menu where the time goes and what would suit this computer.
    fn show_speed(&mut self) {
        self.speed.stale = self.timed != self.options.revision;
        let machine = self.machine();
        let line = |l: Line| {
            Value::map([
                ("name", l.name.into()),
                ("note", l.note.as_str().into()),
                ("value", l.value.as_str().into()),
                ("new", l.new.into()),
            ])
        };
        let lines = machine.lines(&self.speeds());
        let advice = Value::map([
            ("name", machine.name().as_str().into()),
            ("note", machine.note().as_str().into()),
            ("same", (!lines.iter().any(|l| l.new)).into()),
            ("saved", self.profiles.is_some().into()),
            ("rows", lines.into_iter().map(line).collect()),
        ]);
        self.menu.fact("speed", self.speed.data(&self.options));
        self.menu.fact("advice", advice);
    }
    /// Carry out what the player did on the page about speed.
    fn speed_work(&mut self, action: &str) {
        match action {
            "speed_lower" => {
                if let Some(step) = self.speed.step(&self.options)
                    && self.options.set(step.id, step.to)
                {
                    self.menu.mention(step.done);
                }
            }
            "speed_use" => {
                if self.profiles.is_some() && !self.back_up() {
                    return;
                }
                let (machine, mine) = (self.machine(), self.speeds());
                if let Some(look) = machine.look(&mine) {
                    self.options.preset(&look);
                }
                let (frames, wait) = machine.frames();
                self.options.set("view", machine.chunks_for(&mine).into());
                self.options.set("max_fps", frames.into());
                self.options.set("vsync", wait.into());
                if self.options.shaders() {
                    self.options.set("adaptive", true.into());
                    self.options.set("adaptive_fps", machine.aim().into());
                }
                match self.options.save() {
                    Ok(()) => {
                        self.list_profiles();
                        self.menu.mention(if self.profiles.is_some() {
                            "The recommended settings are in use. Your earlier ones are under Profiles, in Backups."
                        } else {
                            "The recommended settings are in use."
                        });
                    }
                    Err(e) => self.menu.say(e),
                }
            }
            "speed_record" => {
                let [w, h] = self.size;
                let about = format!("{}, {w} x {h}", self.options.label());
                self.speed.record(about);
                self.menu.mention(if self.speed.recording() {
                    "Recording starts when you close the menu."
                } else {
                    "The recording stopped."
                });
            }
            "speed_save" => {
                let folder = self.home.join("recordings");
                match self.speed.save(&folder, "Speed recording") {
                    Ok(path) => self
                        .menu
                        .say(format!("The file is saved as {}.", path.display())),
                    Err(e) => self.menu.say(e),
                }
            }
            _ => {}
        }
        self.show_speed();
    }
    /// Whether the game shows its own menus, screens and HUD.
    fn familiar(&self) -> bool {
        self.options.on(FAMILIAR_SETTING)
    }
    fn clear(&self) -> bool {
        self.open && self.menu.hides_hud()
    }
    /// Whether Sparrow should draw the world.
    pub fn wants(&self) -> i32 {
        [
            (self.options.shaders(), WORLD),
            (!self.options.shaders(), FLAT),
            (self.menu.views() && !self.familiar(), VIEWS),
            (self.familiar(), FAMILIAR),
            (self.clear(), CLEAR),
            (self.menu.typing(), TYPING),
            (self.arrange.is_some(), EDITING),
        ]
        .map(|(on, flag)| if on { flag } else { 0 })
        .iter()
        .sum()
    }
    /// Draw what belongs above the items in the menu.
    pub fn above(&mut self, block: &mut Block) -> Result<i32, String> {
        let size = [block.int()?, block.int()?].map(|n| n.clamp(1, 16384) as u32);
        let dpi = block.num()?.clamp(0.5, 8.);
        let menu = &mut self.menu;
        self.share.over(size, |behind, output| {
            menu.draw_above(dpi, size, behind, output);
        })?;
        Ok(0)
    }
    pub fn atlas(&mut self, block: &mut Block, pixels: &[u8]) -> Result<i32, String> {
        self.leave_ground();
        let (d, q) = (&self.share.device, &self.share.queue);
        // Let go of the old one first, since both can be large.
        self.world = None;
        self.plain = None;
        if !self.options.shaders() {
            self.plain = Some(Plain::open(d, q, block, pixels, self.share.clock.clone())?);
            return Ok(0);
        }
        #[cfg(feature = "record")]
        let start = block.place();
        self.world = Some(World::open(
            d,
            q,
            &self.options,
            block,
            pixels,
            self.share.clock.clone(),
        )?);
        #[cfg(feature = "record")]
        crate::tape::write(b'A', &[block.since(start), pixels]);
        Ok(0)
    }
    /// Whether the game's own OpenGL draws the blocks from here on. Only Sparrow's
    /// device has the far view.
    pub fn ground(&mut self) -> bool {
        let far = self.options.lens("far_view") > 0.;
        self.leave_ground();
        if !self.options.shaders() && !far {
            self.grounded = self.ground.get_or_insert_with(Ground::open).is_some();
        }
        if self.grounded {
            self.world = None;
            self.plain = None;
        }
        self.grounded
    }
    fn leave_ground(&mut self) {
        self.grounded = false;
        if let Some(Some(ground)) = &mut self.ground {
            ground.clear();
        }
    }
    fn on_ground(&mut self) -> Option<&mut Ground> {
        self.ground.as_mut()?.as_mut().filter(|_| self.grounded)
    }
    fn drawn(&mut self) -> Result<&mut World, String> {
        self.world
            .as_mut()
            .ok_or_else(|| "The world came before its pictures.".into())
    }
    pub fn far(&mut self, block: &mut Block) -> Result<i32, String> {
        self.far.feed(block)?;
        Ok(0)
    }
    pub fn feed(&mut self, block: &mut Block) -> Result<i32, String> {
        if let Some(ground) = self.on_ground() {
            ground.feed(block)?;
            return Ok(0);
        }
        if let Some(plain) = &mut self.plain {
            plain.feed(block)?;
            return Ok(0);
        }
        #[cfg(feature = "record")]
        let start = block.place();
        self.drawn()?.feed(block)?;
        #[cfg(feature = "record")]
        crate::tape::write(b'F', &[block.since(start)]);
        Ok(0)
    }
    pub fn mesh(&mut self, block: &mut Block, data: &[u8]) -> Result<i32, String> {
        let at = [block.int()?, block.int()?, block.int()?];
        let layer = block.int()?.clamp(0, 7) as usize;
        if self.grounded || self.plain.is_some() {
            if let (Some(ground), 0..4) = (self.on_ground(), layer) {
                ground.mesh(at, layer, data);
            } else if let (Some(plain), 0..4) = (&mut self.plain, layer) {
                plain.mesh(at, layer, data);
            }
            if layer < 3 {
                self.speed.builds();
            }
            return Ok(0);
        }
        #[cfg(feature = "record")]
        crate::tape::write(
            b'M',
            &[
                &[at[0], at[1], at[2], layer as i32]
                    .map(i32::to_ne_bytes)
                    .concat(),
                data,
            ],
        );
        self.drawn()?.mesh(at, layer, data);
        // Water is also sorted again without any change.
        if layer < 3 {
            self.speed.builds();
        }
        Ok(0)
    }
    /// Draw the blocks of Minecraft's own picture, or its `water`.
    pub fn flat(&mut self, block: &mut Block, water: bool) -> Result<i32, String> {
        if let Some(ground) = self.on_ground() {
            if water {
                ground.glass();
                return Ok(0);
            }
            for _ in 0..2 {
                block.int()?;
            }
            let sight = Sight::read(block)?;
            ground.draw(&sight, [block.int()? as u32, block.int()? as u32]);
            return Ok(ground.clears().into());
        }
        let plain = self
            .plain
            .as_mut()
            .ok_or("The world came before its pictures.")?;
        if water {
            if plain.clear() {
                self.share.water(|there, to| plain.glass(there, to))?;
            }
            return Ok(0);
        }
        let size = [block.int()?, block.int()?].map(|n| n.clamp(1, 16384) as u32);
        let sight = Sight::read(block)?;
        plain.light(block.bytes(1024)?);
        let far = &mut self.far;
        self.share
            .blocks(size, |to| plain.draw(&sight, size, to, far))?;
        Ok(1)
    }
    /// Camera settings that the game applies itself.
    pub fn lens(&mut self, block: &mut Block) -> Result<i32, String> {
        block.rewind();
        let look = |id: &str| match &self.world {
            Some(world) => world.lens(id),
            None => self.options.lens(id),
        };
        for id in [
            "distance",
            "shoulder",
            "bobbing",
            "hand",
            "hand_fov",
            "shadows",
            "shadow_range",
            "rainfall",
            "particles",
            "lava",
        ] {
            block.put_num(look(id));
        }
        // Without any light on it, what the hand is made of doesn't matter.
        block.put_num(f32::from(u8::from(look("fullbright") < 1.)));
        block.put_num(look("held_light"));
        block.put_num(look("lightning"));
        // Off, or 32, 64 and 128 chunks.
        let range = match look("far_view") as i32 {
            n @ 1..=3 => 16 << n,
            _ => 0,
        };
        self.far.wish(range);
        block.put_num(range as f32);
        Ok(0)
    }
    /// The game drew its world. Answers how wide a picture from the sun should
    /// be, or 0 for none. The game draws that next and then calls `leave_sun`.
    pub fn keep(&mut self, block: &mut Block) -> Result<i32, String> {
        let size = [block.int()?, block.int()?].map(|n| n.clamp(1, 16384) as u32);
        #[cfg(feature = "record")]
        let start = block.place();
        let look = Look::read(block)?;
        #[cfg(feature = "record")]
        crate::tape::look(block.since(start), size);
        let world = self
            .world
            .as_mut()
            .ok_or("The world came before its pictures.")?;
        if let Some(problem) = world.settle(&self.options) {
            self.menu.say(problem);
        }
        self.share.keep(size, look.depth())?;
        let sun = world.sun_view(&look);
        self.look = Some((look, size));
        let Some((matrix, wide)) = sun else {
            return Ok(0);
        };
        self.share.enter_sun(wide)?;
        block.rewind();
        for n in matrix.as_flattened() {
            block.put_num(*n);
        }
        Ok(wide as i32)
    }
    pub fn leave_sun(&mut self) -> Result<i32, String> {
        self.share.leave_sun()?;
        Ok(0)
    }
    pub fn hand(&mut self, step: i32) -> Result<i32, String> {
        match (step, &self.world) {
            (1, Some(world)) => self.share.enter_hand(world.sheet())?,
            (2 | 3, _) => self.share.shimmer(step == 2),
            _ => self.share.leave_hand(),
        }
        Ok(0)
    }
    /// The game drew the hand. Draw the world around everything it drew.
    pub fn world(&mut self, block: &mut Block) -> Result<i32, String> {
        let hand = [block.num()?, block.num()?];
        let depth = [block.num()?, block.num()?];
        let burns = block.num()?;
        let torch = crate::world::ends(block)?.first().copied();
        let seconds = self.start.elapsed().as_secs_f64();
        let (look, size) = self.look.take().ok_or("The hand came before the world.")?;
        let world = self
            .world
            .as_mut()
            .ok_or("The world came before its pictures.")?;
        #[cfg(feature = "record")]
        let (device, queue) = (self.share.device.clone(), self.share.queue.clone());
        let (far, floor) = (&mut self.far, self.floor);
        self.share.around(depth, |things, output| {
            #[cfg(feature = "record")]
            crate::tape::things(&device, &queue, &things, hand);
            world.burns(burns);
            world.floor(floor);
            world.torch(torch);
            world.draw(&look, seconds, size, things, hand, far, output);
        })?;
        Ok(0)
    }

    /// What the game said last, with what SkyBlock's own layout can't leave out.
    fn show_game(&mut self) {
        let on = |id: &str| self.shown.plugins.contains_key(id);
        let (dungeon, slayer) = (on("sky_dungeon"), on("sky_slayer"));
        let mut game = menu::value(&self.told);
        if let Value::Map(all) = &mut game
            && let Some(sky) = self.book.sky.leave(&self.told, dungeon, slayer)
        {
            Rc::make_mut(all).insert("sky".into(), menu::value(&sky));
        }
        if let Value::Map(all) = &mut game {
            if let Some(now) = self.sky.hypixel.hud(&self.told["board"]["rows"]) {
                Rc::make_mut(all).insert("hypixel".into(), menu::value(&now));
            }
            let drawn = self.drawn.iter().enumerate();
            let drawn = drawn.filter_map(|(n, wide)| Some(json!({"n": n, "wide": (*wide)?})));
            Rc::make_mut(all).insert("drawn".into(), menu::value(&drawn.collect()));
        }
        self.shown.game = game;
    }

    /// With every frame, in menus and without.
    fn show_hypixel(&mut self, now: f64) {
        if self.sky.hypixel.tick(now) {
            let data = menu::value(&self.sky.hypixel.data());
            self.menu.fact("hypixel", data);
            self.show_game();
        }
    }

    /// The lines of the F3 screen, with what only Sparrow knows about itself.
    fn arrange_facts(&self, game: &mut serde_json::Value) {
        let Some(about) = self.plugins.all().find(|a| a.id == "debug") else {
            return;
        };
        if game["debug"].is_null() {
            return;
        }
        if self.plugins.changes().contains_key("hide_address")
            && let Some(name) = game["debug"]["facts"].get_mut("srv_name")
        {
            *name = "Hidden".into();
        }
        let set = |id: &str| self.choices.value(about, id);
        let now = clock::local();
        let clock = if set("sys_half") == true {
            let half = if now.hour < 12 { "AM" } else { "PM" };
            format!("{}:{:02} {half}", (now.hour + 11) % 12 + 1, now.minute)
        } else {
            format!("{:02}:{:02}", now.hour, now.minute)
        };
        let mut own = vec![
            ("gfx_shader", self.options.label()),
            ("sys_clock", clock),
            (
                "sys_api",
                if cfg!(feature = "opengl") {
                    format!("{} (world and HUD), OpenGL (the rest)", share::NAME)
                } else {
                    share::NAME.into()
                },
            ),
        ];
        own.extend(self.speed.facts());
        facts::arrange(game, about, &set, own);
    }

    /// News from the game for the menu.
    pub fn tell(&mut self, block: &mut Block, news: &[u8]) -> Result<i32, String> {
        if let Some(art) = news.strip_prefix(b"art ") {
            let end = art.iter().position(|b| *b == b'\n').unwrap_or(art.len());
            let name = std::str::from_utf8(&art[..end]).map_err(|e| e.to_string())?;
            self.art(name, art.get(end + 1..).unwrap_or_default());
            return Ok(0);
        }
        let news = std::str::from_utf8(news).map_err(|e| e.to_string())?;
        if news.starts_with("{\"book\"") {
            let all: serde_json::Value = serde_json::from_str(news).map_err(|e| e.to_string())?;
            return Ok(self.keep_news(&all, block));
        }
        if news.starts_with("{\"game\"") {
            let mut all: serde_json::Value =
                serde_json::from_str(news).map_err(|e| e.to_string())?;
            self.arrange_facts(&mut all["game"]);
            self.told = all["game"].take();
            self.show_game();
            return Ok(0);
        }
        // The add-on saves the game's options before it passes these on.
        if news.starts_with("{\"profile_") {
            let asked: serde_json::Value = serde_json::from_str(news).map_err(|e| e.to_string())?;
            let live = self.profile_work(&asked["profile_do"]);
            return Ok(i32::from(live));
        }
        let paged = self.paged(news);
        self.menu
            .tell(paged.as_deref().unwrap_or(news), &mut self.options)?;
        if let Some(players) = self.menu.take_players() {
            self.shown.players = players;
        }
        Ok(0)
    }

    /// The game's news with Sparrow's page in place of what lies in a menu of Hypixel. Only the
    /// original game sends that. The newer one asks for the page itself.
    fn paged(&mut self, news: &str) -> Option<String> {
        if !news.contains("\"menu\":{") {
            return None;
        }
        let mut all: serde_json::Value = serde_json::from_str(news).ok()?;
        let view = all["view"].as_object_mut()?;
        let menu = view.remove("menu")?;
        self.sky.hypixel.carry(crate::sky::carried(&menu));
        if let Some(page) = self.sky.hypixel.page(&crate::sky::menu(&menu)) {
            view.insert("page".into(), page);
        }
        Some(all.to_string())
    }

    /// One of the game's own pictures, for themes that look like it.
    fn art(&mut self, name: &str, file: &[u8]) {
        let picture = |file| kestrel_interface::theme::decode(file).ok();
        match name.split_once(' ') {
            None if name == "sizes" => self.letters.sizes = file.into(),
            None if name == "letters" => {
                self.letters.first = picture(file);
                self.letters.pages.clear();
            }
            None if name == "plain" => self.letters.plain = file == [1],
            Some(("page", page)) => {
                if let (Ok(page), Some(picture)) = (page.parse(), picture(file)) {
                    self.letters.pages.insert(page, picture);
                }
            }
            // An empty one says that the pack has none.
            Some(("pack", _)) => {
                let picture = picture(file).map(Rc::new);
                self.menu.parts().0.offer_picture(name, picture.clone());
                self.hud.picture(name, picture);
                return;
            }
            _ => {
                if let Some(picture) = picture(file) {
                    self.hud
                        .picture(&format!("minecraft {name}"), Some(Rc::new(picture)));
                }
                return;
            }
        }
        self.spelled = false;
    }

    /// Something that happened in the game and that the player's book is about.
    /// Answers `HIDE` for a message to leave out, or `USE` with the profile to
    /// change to in the block.
    fn keep_news(&mut self, all: &serde_json::Value, block: &mut Block) -> i32 {
        let word = |name: &str| all[name].as_str().unwrap_or_default();
        self.book.today(word("today"));
        match word("book") {
            "joined" => {
                let now = self.start.elapsed().as_secs_f64();
                let known = |id| self.profiles.as_ref().is_some_and(|p| p.knows(id));
                let wanted = self.book.joined(all, now, known);
                self.show_book();
                if let Some(said) = self.stopped() {
                    // The portal to the server covers everything at first.
                    self.book.over(now + 4., said);
                }
                let here = self.profiles.as_ref().map(|p| p.here);
                if let Some(id) = wanted.filter(|id| here != Some(*id)) {
                    block.rewind();
                    block.put_text(&id.to_string());
                    return USE;
                }
            }
            "switched" => {
                let here = self.profiles.as_ref().map(|p| p.here as f64);
                if here != all["id"].as_f64() {
                    // The menu says what went wrong.
                    return 0;
                }
                let place = self.book.here.as_ref().map_or("", |h| &h.name);
                let profile = self.profiles.as_ref().map_or("", |p| p.name());
                let mut said = format!("Joined {place}. {profile} is in use.");
                if let Some(stopped) = self.stopped() {
                    said = format!("{said} {stopped}");
                }
                self.book.over(self.start.elapsed().as_secs_f64(), said);
            }
            "left" => {
                self.book.left();
                self.sky.hypixel.left();
                self.show_book();
            }
            "title" => {
                let now = self.start.elapsed().as_secs_f64();
                self.book.title(word("text"), now);
                self.sky.hypixel.title(word("text"));
            }
            "arrived" => self.book.arrived(),
            "skyblock" => {
                self.book.sky.see(all);
                let lines = |name: &str| {
                    let list = all[name].as_array().into_iter().flatten();
                    list.filter_map(|l| Some(kestrel_sky::text::clean(l.as_str()?)))
                        .collect()
                };
                let seen = self.sky.seen();
                (seen.board, seen.tab) = (lines("side"), lines("tab"));
                seen.below = lines("under");
                let bar = all["over"].as_str().unwrap_or_default();
                seen.bar = kestrel_sky::text::clean(bar);
                let (board, tab) = (seen.board.clone(), seen.tab.clone());
                let hypixel = &mut self.sky.hypixel;
                hypixel.see(word("title"), &board, &tab, crate::sky::carried(all));
                self.show_game();
            }
            "plays" => self.book.plays(word("text")),
            "clip" => {
                let said = if all["kept"] == true {
                    "Clip saved. Find it in the Journal, under Replays."
                } else {
                    "Nothing is being recorded here. Turn on Replays before you join."
                };
                let now = self.start.elapsed().as_secs_f64();
                self.book.over(now, said.into());
            }
            "taped" => {
                self.book.taped();
                self.show_book();
            }
            "shot" => {
                self.book.shot(word("file"));
                self.show_book();
            }
            "chat" => {
                let now = self.start.elapsed().as_secs_f64();
                if self.book.chat(all, now) {
                    return HIDE;
                }
                if word("by").is_empty() {
                    let commands = all["commands"].as_array().into_iter().flatten();
                    let commands: Vec<_> = commands
                        .filter_map(|c| Some(c.as_str()?.to_string()))
                        .collect();
                    if { &mut self.sky.hypixel }.hear(word("text"), &all["runs"], &commands) {
                        self.book.chat.quiet();
                        return HIDE;
                    }
                }
                if self.options.on("read_chat") {
                    let words = all["text"].as_str().unwrap_or_default();
                    self.voice.next(words, self.pace());
                }
                return 0;
            }
            "chat_cleared" => self.book.forget_chat(),
            _ => {}
        }
        0
    }
    /// How fast the voice reads, from -10 to 10. Each 10 is three times as fast.
    fn pace(&self) -> i32 {
        ((self.options.num("read_speed") / 100.).max(0.1).log(3.) * 10.).round() as i32
    }
    /// Show the menu what the book has now.
    /// Which plugins do nothing here because of the server's rules, for the player who has them on.
    fn stopped(&self) -> Option<String> {
        self.book.guest()?;
        let off = |a: &&kestrel_plugins::About| {
            self.choices.on(a) && self.book.stops(a).is_some_and(|s| s.all)
        };
        let names: Vec<_> = { self.plugins.all().filter(off) }
            .map(|a| &*a.name)
            .collect();
        let names = names.join(", ");
        if names.is_empty() {
            return None;
        }
        Some(match self.book.strict() {
            Some(server) => format!("Off because of the rules of {server}: {names}"),
            None => format!("Off on servers: {names}"),
        })
    }
    fn show_book(&mut self) {
        let names = self.profiles.as_ref().map_or_else(Vec::new, |p| p.names());
        for (name, value) in self.book.data(&names) {
            self.menu.fact(name, value);
        }
        self.menu.shots(self.book.shots.pictures());
    }
    /// The plugins that are made for the pause menu. They look at a running game, so the
    /// main menu has none.
    fn extras(&self) -> Vec<Extra<'_>> {
        if self.homely {
            return Vec::new();
        }
        let all = self.plugins.all().filter(|a| a.pauses());
        let (shown, paint) = (self.plugins.latest(), self.menu.paint());
        all.map(|about| {
            let only = about.group == PAUSE;
            let rows = |s: &kestrel_plugins::Shown| {
                hud::rows(if only { &s.rows } else { &s.widget }, &paint)
            };
            Extra {
                about,
                on: self.choices.on(about),
                only,
                rows: shown.get(&about.id).map_or(Value::Null, rows),
            }
        })
        .collect()
    }
    /// Show the screen of the plugin that has one open.
    fn show_app(&mut self) {
        let id = if self.open && self.arrange.is_none() {
            self.menu.app()
        } else {
            String::new()
        };
        self.plugins.open(&id);
        self.sky.show(&id);
        if id.is_empty() {
            return;
        }
        let rows = match self.sky.rows(&id) {
            Some(rows) => Some(&rows[1]),
            None => self.plugins.latest().get(&id).map(|s| &s.screen),
        };
        let rows = rows.map(|rows| hud::screen(rows, &self.menu.paint()));
        let stopped = self.plugins.stopped(&id).unwrap_or_default();
        let app = Value::map([
            ("stopped", stopped.into()),
            ("parts", rows.unwrap_or_default()),
        ]);
        self.menu.fact("app_data", app);
    }
    /// The keys that open the screens of plugins that are on.
    fn openers(&self) -> Vec<(i32, String)> {
        let on = self.plugins.all().filter(|a| self.choices.on(a));
        let key = |a: &About| self.choices.value(a, &a.opener()?.id).as_i64();
        on.filter_map(|a| Some((key(a).filter(|k| *k != 0)? as i32, a.id.clone())))
            .collect()
    }
    /// The game wants one of the menu's pages, as if a key for it went down.
    #[cfg(not(feature = "opengl"))]
    pub fn open_page(&mut self, page: &str) {
        let now = self.start.elapsed().as_secs_f64();
        self.opening = self.menu.shows_apps().then(|| (page.into(), now));
    }
    /// Notice when the key for a plugin's screen goes down while playing.
    fn hear_openers(&mut self, held: &[i32], now: f64) {
        let keys = self.openers();
        if self.open {
            // The key that closes a screen must not open it again.
            self.pushed = keys.into_iter().map(|k| k.0).collect();
            return;
        }
        let new = |k: &&(i32, String)| held.contains(&k.0) && !self.pushed.contains(&k.0);
        if let Some((_, id)) = keys.iter().find(new)
            && self.menu.shows_apps()
        {
            self.opening = Some((id.clone(), now));
        }
        self.pushed = held.iter().copied().collect();
    }
    /// Put all colors of plugins to the one of the HUD's text, or back again.
    fn theme_colors(&mut self, back: bool) -> Result<(), String> {
        let all: Vec<_> = self.plugins.all().cloned().collect();
        if back {
            for (id, setting, value) in std::mem::take(&mut self.colors) {
                if let Some(about) = all.iter().find(|a| a.id == id) {
                    self.choices.set(about, &setting, &value)?;
                }
            }
            return Ok(());
        }
        self.colors.clear();
        for about in &all {
            for s in about.settings.iter().filter(|s| s.kind == Kind::Color) {
                let old = self.choices.value(about, &s.id);
                self.colors.push((about.id.clone(), s.id.clone(), old));
                self.choices.set(about, &s.id, &THEME.into())?;
            }
        }
        self.menu
            .undoable("All of them follow the theme.", "colors");
        Ok(())
    }
    /// Follow what plays in other apps, for as long as anything needs it.
    fn listen(&mut self, now: f64) {
        let part = |a: &About| a.id == NOW_PLAYING && self.choices.on(a);
        let part = !self.safe && self.plugins.all().any(part);
        let shown = part || self.shows("media");
        let asked = self.options.on("music_yield");
        self.media.want(shown, asked);
        self.quiet = asked && self.media.plays();
        if let Some((name, picture)) = self.media.picture() {
            self.hud.picture(&name, Some(Rc::new((*picture).clone())));
            self.menu.show_picture(&name, picture);
        }
        // Its clock counts seconds, so there is no need to draw the HUD anew more often.
        if now >= self.heard + 0.25 || !part {
            self.heard = now;
            self.shown.media = if part { self.media.data() } else { Value::Null };
        }
    }
    /// Show the pause menu or the main menu its widgets.
    fn show_widgets(&mut self, now: f64) {
        self.watch_card();
        self.listen(now);
        if !self.paused && !self.homely {
            return;
        }
        let home = self.homely;
        let list = widgets::data(self.options.widgets(home), &self.extras(), EXAMPLE, home);
        self.menu.fact("widgets", list);
        self.menu.fact("media", self.media.data());
        self.seen.card = self.card.now().unwrap_or_default();
        if home {
            self.show_discord();
            // Minecraft only tells the time to plugins while someone plays.
            let (now, seen) = (clock::local(), &mut self.seen.always);
            (seen.month, seen.day, seen.weekday) = (now.month, now.day, now.weekday);
            (seen.hour, seen.minute) = (now.hour, now.minute);
        }
        // Written the way the player set the clock on the HUD.
        let clock = self.plugins.find("clock");
        let half = clock.is_none_or(|c| self.choices.value(c, "half") != false);
        let session = self.session.data(now, &self.seen, half, &self.times);
        self.menu.fact("session", session);
    }
    fn show_discord(&mut self) {
        let about = self.plugins.all().find(|a| a.id == "discord");
        let on = about.filter(|a| self.choices.on(a) && !self.safe);
        let game = self.sky.seen().sky;
        let status = on.map(|a| {
            let server = &self.seen.server;
            let skyblock = self.choices.value(a, "skyblock");
            let text = if self.homely {
                "In the menu".into()
            } else if let Some(text) = skyblock.as_str().and_then(|what| on_skyblock(&game, what)) {
                text
            } else if server.on == 0 {
                "In a world of their own".into()
            } else if self.choices.value(a, "server") == true && server.address.str() != "Hidden" {
                format!("On {}", server.address.str())
            } else {
                "On a server".into()
            };
            (self.choices.value(a, "app"), text)
        });
        let status = status.map(|(app, text)| (app.as_str().unwrap_or_default().to_string(), text));
        self.discord
            .show(status.as_ref().map(|(app, text)| (&**app, text.clone())));
    }
    /// Load the picture for the plugin that shows one of the player's own.
    fn own_picture(&mut self) {
        let about = self.plugins.all().find(|a| a.id == "picture");
        let on = about.filter(|a| self.choices.on(a));
        let file = on.map(|a| self.choices.value(a, "file"));
        let file = file.and_then(|f| f.as_str().map(str::to_string));
        let file = file.unwrap_or_default();
        if self.pictured != file {
            // Only a file directly in that folder.
            let plain = Path::new(&file).file_name().is_some_and(|n| *n == *file);
            let at = self.game.join("pictures").join(&file);
            let picture = plain.then(|| menu::load_picture(&at.to_string_lossy(), menu::WHOLE));
            self.hud
                .picture("own picture", picture.flatten().map(Rc::new));
            self.pictured = file;
        }
    }
    /// Show who can play, and switch once that is possible.
    fn show_accounts(&mut self, player: &str) {
        let Some(accounts) = self.accounts.as_mut().filter(|_| self.homely) else {
            return;
        };
        if let Some(a) = accounts.next() {
            let who = [a.name(), a.id(), a.session()].map(Into::into);
            self.menu.request("account", who.into());
            if let Some(Err(e)) = self.profiles.as_mut().map(|p| p.free(a.id())) {
                self.menu.say(e);
            }
            self.list_profiles();
        }
        if let Some(accounts) = &mut self.accounts
            && accounts.news(player)
        {
            let always = self.profiles.as_ref().map(Profiles::always);
            let data = accounts.data(player, &always.unwrap_or_default());
            self.menu.fact("accounts", data);
        }
    }
    /// Carry out what the player did with the widgets.
    fn widget_work(&mut self, all: Vec<(String, Vec<Value>)>) {
        for (action, args) in all {
            let word = |i: usize| args.get(i).map(|a| a.text()).unwrap_or_default();
            match &*action {
                "widget_press" => self.plugins.press(&word(0), &word(1), ""),
                "app_press" if self.sky.knows(&word(0)) => {
                    self.sky.press(&word(0), &word(1), &word(2));
                }
                "app_press" => self.plugins.press(&word(0), &word(1), &word(2)),
                "app_again" => {
                    self.plugins.again(&word(0));
                    self.choose();
                }
                "colors_theme" | "colors_restore" => {
                    if let Err(e) = self.theme_colors(action == "colors_restore") {
                        self.menu.say(e);
                    }
                    self.choose();
                    self.list_plugins();
                }
                "media_do" => self.media.act(&word(0), &args[1]),
                "timer_add" => {
                    let now = self.start.elapsed().as_secs_f64();
                    self.session.time(now, args[0].num().unwrap_or(0.));
                }
                _ => {
                    let mut home = self.homely;
                    let mut list = self.options.widgets(home).clone();
                    let mut switch = None;
                    if action == "widget_restore" {
                        if let Some((there, before, plugin)) = self.removed.take() {
                            (home, list) = (there, before);
                            switch = plugin.map(|id| (id, true));
                        }
                    } else {
                        let before = list.clone();
                        let extras = self.extras();
                        switch = widgets::act(&mut list, &action, &args, &extras);
                        if action == "widget_remove" {
                            let gone = widgets::name(&word(0), &extras);
                            let told = format!("{gone} is removed.");
                            self.menu.undoable(told, "widget");
                            self.removed = Some((home, before, switch.clone().map(|s| s.0)));
                        }
                    }
                    *self.options.widgets_mut(home) = list;
                    if let Some((id, on)) = switch {
                        if let Err(e) = self.choices.switch(&id, on) {
                            self.menu.say(e);
                        }
                        self.choose();
                        self.list_plugins();
                    }
                }
            }
        }
    }
    /// What the graphics card's driver answers, once it had time to.
    fn show_card(&mut self) {
        let card = self.card.now().filter(|c| c.load >= 0. || c.used >= 0.);
        let card = card.map(|c| Value::map([("heat", (c.heat >= 0.).into())]));
        self.menu.fact("card", card.unwrap_or_default());
    }
    /// Carry out what the player did with their notes, chat or screenshots.
    fn book_work(&mut self, all: Vec<(String, Vec<Value>)>) {
        for (action, args) in all {
            match self.book.act(&action, &args) {
                Ok(Then::Say(said)) => self.menu.mention(said),
                Ok(Then::Ask(name, args)) => self.menu.request(name, args),
                Ok(Then::Large(path)) => {
                    let picture = self.menu.large(&path);
                    self.menu.fact("shot_large", picture.as_str().into());
                }
                Ok(Then::Nothing) => {}
                Err(e) => self.menu.say(e),
            }
            // Chat has its own list, which follows each message.
            if !action.starts_with("chat_") {
                self.show_book();
            }
        }
    }
    fn save_book(&mut self, all: bool) {
        let now = self.start.elapsed().as_secs_f64();
        for problem in self.book.save(now, all) {
            self.menu.say(problem);
        }
    }

    /// Tell the HUD how the player wants to see each plugin.
    fn set_options(&mut self) {
        let all = self.plugins.all().filter(|a| self.choices.on(a));
        let one = |a: &About| (a.id.clone(), panel::options(Some((a, &self.choices))));
        self.shown.options = all.map(one).collect();
        // Looks from before the HUD had themes move to the options once.
        let old = self.choices.looks();
        if !old.is_empty() {
            self.options.adopt_looks(old);
            let kept = self.options.save();
            if let Err(e) = kept.and_then(|()| self.choices.drop_looks()) {
                self.menu.say(e);
            }
        }
    }
    /// Tell the game what to record.
    fn set_replays(&mut self) {
        let about = self.plugins.all().find(|a| a.id == "replays");
        let on = about.filter(|a| self.choices.on(a) && !self.safe);
        let is = |id| on.is_some_and(|a| self.choices.value(a, id) == true);
        let keep = on.and_then(|a| self.choices.value(a, "keep").as_f64());
        let keep = keep.unwrap_or(20.) as i32;
        let all = vec![is("worlds").into(), is("servers").into(), keep.into()];
        self.menu.request("replays", all);
    }
    /// Let the plugins follow the player's choices.
    fn choose(&mut self) {
        let problems = self.plugins.choose(&self.choices);
        self.choose_sky();
        self.book.says.settle(self.plugins.all(), &self.choices);
        self.watch_card();
        self.set_replays();
        if !problems.is_empty() {
            self.menu.say(problems.join(" "));
        }
    }
    fn choose_sky(&mut self) {
        let ours = self.plugins.all().filter(|a| self.sky.knows(&a.id));
        let on = ours.filter(|a| self.choices.on(a) && !self.safe);
        let set = |a: &About| {
            let all = a.settings.iter();
            all.map(|s| (s.id.clone(), self.choices.value(a, &s.id)))
                .collect()
        };
        let on: Vec<_> = on.collect();
        let all: kestrel_sky::Settings = on.iter().map(|a| (a.id.clone(), set(a))).collect();
        let key = |s: &&kestrel_plugins::Setting| s.kind == Kind::Key;
        let keys = on.iter().flat_map(|a| {
            let keys = a.settings.iter().filter(key);
            keys.filter_map(|s| self.choices.value(a, &s.id).as_i64())
        });
        let keys = keys.filter(|k| *k != 0).map(|k| k as i32).collect();
        self.sky.choose(all, keys);
    }
    /// Add what someone dropped on the window. Copying can take a while.
    fn take_drops(&mut self, now: f64) {
        crate::drops::watch(self.options.on("raw_mouse"));
        let (plugins, new): (Vec<_>, Vec<_>) = crate::drops::taken().into_iter().partition(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wasm"))
        });
        for file in plugins {
            let said = self.add_plugin(&file).unwrap_or_else(|e| {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                format!("{name} can't be added. {e}")
            });
            self.announce(now, said);
        }
        if let Some(Arrange { what, editor, .. }) = &mut self.arrange {
            let ui = match what {
                What::Hud => self.hud.parts().0,
                What::Menu => self.menu.parts().0,
            };
            new.iter().for_each(|file| editor.bring(ui, file));
        } else if !new.is_empty() {
            let (send, game) = (self.dropped.0.clone(), self.game.clone());
            std::thread::spawn(move || {
                for path in new {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let done = kestrel_store::import::take(&path, &game).unwrap_or_else(|| {
                        Err(format!("{name} is neither a resource pack nor a world."))
                    });
                    let _ = send.send(done);
                }
            });
        }
        while let Ok(done) = self.dropped.1.try_recv() {
            let (said, kind) = done.unwrap_or_else(|e| (e, ""));
            if !kind.is_empty() {
                self.menu.request("dropped", vec![kind.into()]);
            }
            self.announce(now, said);
        }
    }
    /// Say something in the menu, or over the game.
    fn announce(&mut self, now: f64, said: String) {
        if self.open {
            self.menu.mention(said);
        } else {
            self.book.over(now, said);
        }
    }
    /// Keep a plugin that was dropped on the window. `renew` then finds its file.
    /// A new one stays off, and so does one that can do more than before.
    fn add_plugin(&mut self, file: &Path) -> Result<String, String> {
        let own: Vec<_> = { self.known.iter() }
            .filter(|a| !self.added.contains(&a.id))
            .collect();
        let bytes = about::load(file)?;
        let new = about::check(&bytes, &own)?;
        let old = self.known.iter().find(|a| a.id == new.id);
        let name = &new.name;
        let say = match old {
            Some(old) if !about::grew(&new, old) => format!("{name} is updated."),
            Some(_) => {
                self.choices.rest(&new.id)?;
                format!(
                    "{name} is updated. It can do more than before, so it is off until you turn it on again."
                )
            }
            None => {
                self.choices.rest(&new.id)?;
                format!("{name} is added. Turn it on under Plugins.")
            }
        };
        about::put(&bytes, &own, &self.home.join("plugins"), true)?;
        Ok(say)
    }
    /// Take over plugin files that are new, different or gone.
    fn renew(&mut self, now: f64) {
        let Some(found) = self.renewed.1.try_iter().last() else {
            return;
        };
        self.known = found.all.iter().map(|p| p.0.clone()).collect();
        self.added = found.added;
        let mut said = found.problems;
        if !self.safe {
            // The launcher may have turned it on along with adding it.
            self.choices.refresh();
            let (fresh, problems) = self.plugins.renew(found.all);
            said.extend(problems);
            let on: Vec<_> = { self.plugins.all() }
                .filter(|a| self.choices.on(a) && fresh.contains(&a.name))
                .map(|a| format!("{} is loaded.", a.name))
                .collect();
            said.extend(on);
            self.choose();
        }
        self.list_plugins();
        if !said.is_empty() {
            self.announce(now, said.join(" "));
        }
    }
    /// What this computer remembers that the player bought.
    #[cfg(not(feature = "opengl"))]
    pub fn owned(&self) -> Vec<String> {
        cosmetics::owned(&self.home)
    }
    /// The server said what belongs to the player.
    #[cfg(not(feature = "opengl"))]
    pub fn owns(&mut self, ids: Vec<String>) {
        if let Err(e) = cosmetics::set_owned(&self.home, &ids) {
            let problem = format!("Sparrow could not remember what you bought. {e}");
            self.menu.say(problem);
        }
        self.options.owns(ids);
    }
    /// Tell the game how the main menu should be, when that is different.
    fn home(&mut self) {
        let o = &self.options;
        let hours = match o.text("home_time") {
            "My clock" => "clock",
            "Day" => "day",
            "Evening" => "evening",
            "Night" => "night",
            _ => "left",
        };
        let loud = o.num("home_volume") / 100.;
        // A model, or one of two words.
        let pet = o.pet();
        let beside = match pet {
            Some(pet) => pet.model.to_string(),
            None if o.text("home_bird") == cosmetics::NOBODY => "nobody".into(),
            None => "bird".into(),
        };
        let choice = vec![
            json!(hours),
            json!(o.on("home_sounds")),
            json!(loud),
            json!(beside),
            json!(o.on("calm")),
            json!(self.quiet),
        ];
        if choice != self.staged.0 {
            flight::fly_with(pet.map(|p| p.flight()).as_deref());
            self.staged.0 = choice.clone();
            self.menu.request("home_choice", choice);
        }
        let view = self.menu.home_view();
        if view != self.staged.1 {
            self.staged.1 = view.clone();
            self.menu.request("home_look", vec![view.into()]);
        }
    }
    /// Read the profiles again and show them.
    fn list_profiles(&mut self) {
        if let Some(profiles) = &mut self.profiles {
            profiles.look_around(&self.known, &self.choices);
        }
        self.show_profiles();
    }
    fn show_profiles(&mut self) {
        self.listed = self.options.revision;
        if let Some(p) = &self.profiles {
            let here = [
                ("id", (p.here as f64).into()),
                ("name", Value::from(p.name())),
            ];
            self.menu.fact("profiles", p.list(&self.options.label()));
            self.menu.fact("profile", Value::map(here));
            self.menu.fact("backups", p.backups());
            self.menu.fact("themes", p.themes());
        }
    }
    /// Carry out what the player did with a profile: its name and what goes with
    /// it. Answers whether the game has to read its options again.
    fn profile_work(&mut self, asked: &serde_json::Value) -> bool {
        let word = |i: usize| match &asked[i] {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let id = |i: usize| word(i).parse::<f64>().unwrap_or(0.) as u64;
        let action = word(0);
        match &*action {
            "profile_use" => return self.switch(id(1)),
            "profile_backup" => {
                self.back_up();
                self.list_profiles();
                return false;
            }
            _ => {}
        }
        self.choices.refresh();
        let saved = self.options.save();
        let Some(profiles) = &mut self.profiles else {
            return false;
        };
        let choices = &mut self.choices;
        let mut again = false;
        let done = saved.and_then(|()| {
            Ok(match &*action {
                "profile_duplicate" => {
                    profiles.add(Some(id(1)), &word(2), choices)?;
                    format!("{} is ready.", word(2).trim())
                }
                "profile_new" => {
                    profiles.add(None, &word(1), choices)?;
                    format!("{} is ready.", word(1).trim())
                }
                "profile_rename" => {
                    profiles.rename(id(1), &word(2))?;
                    String::new()
                }
                "profile_remove" => {
                    let name = profiles.remove(id(1), choices)?;
                    format!("{name} is deleted. Its last backup is below.")
                }
                "profile_restore" => {
                    let (id, name) = profiles.restore(&word(1), choices)?;
                    again = id == profiles.here;
                    format!("{name} is back to how it was then.")
                }
                "profile_unsave" => {
                    profiles.forget_backup(&word(1))?;
                    "The backup is deleted.".into()
                }
                "profile_theme" => {
                    profiles.use_theme(&word(1))?;
                    String::new()
                }
                _ => String::new(),
            })
        });
        let done = done.map(|said| {
            if again || action == "profile_theme" {
                self.take_over(&said);
            } else {
                self.list_profiles();
                self.show_book();
                if !said.is_empty() {
                    self.menu.mention(said);
                }
            }
        });
        if let Err(e) = done {
            self.menu.say(e);
        }
        again
    }
    /// Use another profile's settings, look, HUD, theme and plugins. Whatever
    /// goes wrong is said in the menu, and the game goes on.
    fn switch(&mut self, id: u64) -> bool {
        let Some(profiles) = &mut self.profiles else {
            return false;
        };
        let saved = self.options.save();
        if let Err(e) = saved.and_then(|()| profiles.switch(id)) {
            self.menu.say(e);
            return false;
        }
        profiles.look_around(&self.known, &self.choices);
        let said = format!("Now using {}.", profiles.name());
        self.take_over(&said);
        true
    }
    /// Read everything about the profile in use again.
    fn take_over(&mut self, said: &str) {
        let Some(profiles) = &mut self.profiles else {
            return;
        };
        let id = profiles.here;
        let mut notices = Vec::new();
        self.looks = Looks::new(profiles.theme(), &profiles.folder());
        notices.extend(refresh(&self.looks));
        let file = profiles.folder().join("kestrel-options.json");
        match Options::open_with(&file, &self.shaders, 70.) {
            Ok((mut options, notice)) => {
                // Whoever watches the options has to see that they changed.
                options.revision = self.options.revision + 1;
                self.speed.adapt = Default::default();
                options.knows(FAMILIAR_SETTING);
                options.owns(cosmetics::owned(&self.home));
                if cfg!(windows) {
                    options.knows("raw_mouse");
                }
                self.options = options;
                notices.extend(notice);
            }
            Err(e) => notices.push(e),
        }
        match self.menu.reload(self.looks.folder(menu::FILE)) {
            Ok(()) if self.menu.message().is_empty() => {}
            Ok(()) => notices.push(self.menu.message().into()),
            Err(e) => notices.push(e),
        }
        match self.hud.reload(self.looks.folder(hud::FILE)) {
            Ok(()) if self.hud.problem.is_empty() => {}
            Ok(()) => notices.push(self.hud.problem.clone()),
            Err(e) => notices.push(e),
        }
        self.listening = None;
        self.choices.refresh();
        self.choices.profile(id);
        notices.extend(self.plugins.choose(&self.choices));
        self.choose_sky();
        self.book.says.settle(self.plugins.all(), &self.choices);
        self.watch_card();
        self.set_replays();
        self.list_plugins();
        self.list_profiles();
        if !notices.is_empty() {
            self.menu.say(notices.join(" "));
        } else if !said.is_empty() {
            self.menu.mention(said);
        }
    }
    /// Answers whether that worked.
    fn back_up(&mut self) -> bool {
        let Some(profiles) = &mut self.profiles else {
            return false;
        };
        self.choices.refresh();
        let done = self.options.save();
        match done.and_then(|()| profiles.back_up(&self.choices)) {
            Ok(name) => {
                self.menu.mention(format!("Backed up {name}."));
                true
            }
            Err(e) => {
                self.menu.say(e);
                false
            }
        }
    }
    fn list_plugins(&mut self) {
        self.set_options();
        // Say so beside the settings that a plugin leaves without an effect.
        let hides = |a: &&kestrel_plugins::About| {
            a.changes.iter().any(|c| c == "rain") && self.choices.on(a)
        };
        self.options.blocked = match self.plugins.all().find(hides) {
            Some(a) => ["rainfall", "downpour", "soak"]
                .map(|id| {
                    (
                        id,
                        format!("The {} plugin is on, so nothing falls.", a.name),
                    )
                })
                .into(),
            None => Default::default(),
        };
        let added = |id: &str| self.added.contains(id);
        let stopped = |a: &kestrel_plugins::About| self.book.stops(a);
        let list = panel::data(self.plugins.all(), &self.choices, &added, &stopped);
        self.menu.fact("plugins", list);
        let waiting = self.listening.as_deref().unwrap_or_default();
        self.menu.fact("listening", waiting.into());
        let changed = |what: What| Value::from(self.looks.changed(what.file()));
        let layout = [("hud", changed(What::Hud)), ("menu", changed(What::Menu))];
        self.menu.fact("layout", Value::map(layout));
        self.brief();
    }
    /// Tell the editor how the plugins and the HUD's look are now.
    fn brief(&mut self) {
        let Some(Arrange { editor, .. }) = &mut self.arrange else {
            return;
        };
        let added = |id: &str| self.added.contains(id);
        let list = panel::data(self.plugins.all(), &self.choices, &added, &|a| {
            self.book.stops(a)
        });
        editor.fact("plugins", list);
        editor.fact("hud", self.options.hud_data());
        let waiting = self.listening.as_deref().unwrap_or_default();
        editor.fact("listening", waiting.into());
    }
    /// Remember how everything outside of the editor's file is, for undoing.
    fn keep_outside(&mut self) {
        if let Some(arrange) = &mut self.arrange {
            let now = (
                self.options.hud().clone(),
                self.choices.export(self.choices.at()),
            );
            arrange.kept.insert(arrange.version, now);
        }
    }
    /// Carry out what the editor asked for that isn't in its file.
    fn outside(&mut self, asks: Vec<Out>) {
        let mut other = false;
        for ask in asks {
            let problem = match ask {
                Out::Do(n, name, args) => {
                    let problem = self.outside_one(&name, &args);
                    if let Some(arrange) = &mut self.arrange {
                        arrange.version = n;
                    }
                    self.keep_outside();
                    problem
                }
                Out::Back(n) => {
                    let Some(arrange) = &mut self.arrange else {
                        return;
                    };
                    arrange.version = n;
                    let Some((hud, plugins)) = arrange.kept.get(&n).cloned() else {
                        continue;
                    };
                    self.options.set_hud(hud);
                    let id = self.choices.at();
                    let done = self.choices.import(id, &plugins);
                    self.choose();
                    done.err()
                }
                Out::Other => {
                    other = true;
                    None
                }
                _ => None,
            };
            if let (Some(problem), Some(arrange)) = (problem, &mut self.arrange) {
                arrange.editor.say(problem);
            }
        }
        self.list_plugins();
        if self.arrange.is_some()
            && let Some((id, _)) = self.opening.take()
        {
            self.edited();
            self.menu.open_app(&id, "");
            return;
        }
        if other && let Some(what) = self.arrange.as_ref().map(|a| a.what) {
            self.edited();
            self.edit(match what {
                What::Hud => What::Menu,
                What::Menu => What::Hud,
            });
        }
    }
    fn outside_one(&mut self, name: &str, args: &[Value]) -> Option<String> {
        let all: Vec<_> = self.plugins.all().collect();
        if name == "app_open" {
            let id = args.first().map(|a| a.text().to_string());
            self.opening = id.map(|id| (id, 0.));
            return None;
        }
        if name == "key_listen" {
            let id = args.first().map(|a| a.text().to_string());
            self.listening = id.filter(|id| panel::named(&all, id).is_some());
            return None;
        }
        if self.options.hud_act(name, args) {
            return None;
        }
        let done = panel::act(&all, &mut self.choices, name, args)?;
        self.choose();
        done.err()
    }

    /// Start changing the HUD or the menus.
    fn edit(&mut self, what: What) {
        let stage = Stage::new(&self.share.device, &self.share.queue, FORMAT);
        let (ui, page) = match what {
            What::Hud => self.hud.parts(),
            What::Menu => {
                let (ui, page, _) = self.menu.parts();
                (ui, page)
            }
        };
        match Arrange::open(what, &self.looks, ui, stage) {
            Ok(arrange) => {
                page.reset();
                self.listening = None;
                self.arrange = Some(arrange);
                self.keep_outside();
                let fonts = self.hud.fonts();
                let fonts = { fonts.iter() }.map(|f| Value::map([("name", f.as_str().into())]));
                let fonts = fonts.collect();
                if let Some(Arrange { editor, .. }) = &mut self.arrange {
                    editor.fact("fonts", fonts);
                    editor.letters(FAMILY, self.letters.fonts());
                }
                self.brief();
            }
            Err(e) => self.menu.say(e),
        }
    }
    /// Save what is left and go back to the menu.
    fn edited(&mut self) {
        if let Some(mut arrange) = self.arrange.take() {
            match arrange.what {
                What::Hud => arrange.editor.finish(self.hud.parts().0),
                What::Menu => arrange.editor.finish(self.menu.parts().0),
            }
            arrange.work(&self.looks);
            self.listening = None;
            self.list_plugins();
        }
    }
    fn original(&mut self, what: What) {
        let file = what.file();
        let done = self.looks.original(file).and_then(|kept| {
            let folder = self.looks.folder(file);
            match what {
                What::Hud => self.hud.reload(folder)?,
                What::Menu => self.menu.reload(folder)?,
            }
            Ok(kept)
        });
        self.menu.say(match done {
            Ok(kept) => {
                format!("Back to how it came. Your version is in this profile's folder as {kept}.")
            }
            Err(e) => e,
        });
        self.list_plugins();
    }
    /// Draw the editor over what it changes.
    fn arrange(&mut self, now: f64, dpi: f32, size: [u32; 2]) -> Result<(), String> {
        let Some(arrange) = &mut self.arrange else {
            return Ok(());
        };
        let window = size.map(|n| n as f32 / dpi);
        let screen = arrange.editor.screen_size().unwrap_or(size);
        let (ui, page, zoom) = match arrange.what {
            What::Hud => {
                let zoom = self.hud.scale(screen) / dpi;
                let (ui, page) = self.hud.parts();
                (ui, page, zoom)
            }
            What::Menu => self.menu.parts(),
        };
        let whole = screen.map(|n| n as f32 / dpi / zoom);
        arrange.editor.update(ui, now, window, whole, zoom);
        self.share.over(size, |behind, output| {
            arrange.draw(ui, page, dpi, size, behind, output);
        })?;
        let after = arrange.work(&self.looks);
        if let Some(text) = after.copy {
            self.menu.request("copy", vec![text.into(), "".into()]);
        }
        if after.paste {
            self.menu.request("paste", Vec::new());
        }
        if !after.asks.is_empty() {
            self.outside(after.asks);
        }
        if after.closed {
            self.edited();
        }
        Ok(())
    }
    fn arranges(&self, what: What) -> bool {
        self.arrange.as_ref().is_some_and(|a| a.what == what)
    }
    /// Carry out what the player did in the menu.
    fn menu_work(&mut self) -> Vec<Ask> {
        let all: Vec<_> = self.plugins.all().collect();
        let (choices, listening) = (&mut self.choices, &mut self.listening);
        let (mut touched, mut problem, mut layout) = (false, None, None);
        let (mut noted, mut speed, mut placed) = (Vec::new(), None, Vec::new());
        let (mut account, mut again) = (None, false);
        let mut touch = None;
        let asks = self.menu.work_with(&mut self.options, &mut |name, args| {
            if book::knows(name) {
                noted.push((name.to_string(), args.to_vec()));
                return true;
            }
            if ["widget_", "app_", "colors_"]
                .iter()
                .any(|p| name.starts_with(p))
                || matches!(name, "media_do" | "timer_add")
            {
                placed.push((name.to_string(), args.to_vec()));
                return true;
            }
            if accounts::knows(name) {
                account = Some((name.to_string(), args.to_vec()));
                return true;
            }
            if let ("pad_measure" | "pad_use", id) = (name, args.first()) {
                touch = Some(id.and_then(Value::num).map(|n| n as u32));
                return true;
            }
            if name.starts_with("speed_") {
                speed = Some(name.to_string());
                return true;
            }
            layout = match name {
                "hud_arrange" => Some((What::Hud, true)),
                "hud_original" => Some((What::Hud, false)),
                "menu_edit" => Some((What::Menu, true)),
                "menu_original" => Some((What::Menu, false)),
                _ => layout,
            };
            if name.starts_with("hud_") || matches!(name, "menu_edit" | "menu_original") {
                return true;
            }
            let id = args.first().map(|a| a.text().to_string());
            if let ("key_listen", Some(id)) = (name, id)
                && panel::named(&all, &id).is_some()
            {
                *listening = Some(id);
                touched = true;
                return true;
            }
            if name == "compare_again" {
                again = true;
                return true;
            }
            if let ("key_put", [id, code]) = (name, args)
                && panel::named(&all, &id.text()).is_some()
            {
                let code = code.num().unwrap_or(0.) as i32;
                problem = panel::key(&all, choices, &id.text(), code).err();
                touched = true;
                return true;
            }
            let done = panel::act(&all, choices, name, args);
            touched |= done.is_some();
            if let Some(Err(e)) = &done {
                problem = Some(e.clone());
            }
            done.is_some()
        });
        self.again |= again;
        match touch {
            Some(Some(id)) => self.pad.choose(id),
            Some(None) => self.pad.measure(),
            None => {}
        }
        self.book_work(noted);
        self.widget_work(placed);
        if let (Some((action, args)), Some(accounts)) = (account, &mut self.accounts) {
            let id = args.first().map(Value::text).unwrap_or_default();
            accounts.act(&action, &id, kestrel_account::Online);
        }
        if let Some(action) = speed {
            self.speed_work(&action);
        }
        if touched {
            self.choose();
            self.list_plugins();
            self.list_profiles();
        }
        if let Some(problem) = problem {
            self.menu.say(problem);
        }
        match layout {
            Some((what, true)) => self.edit(what),
            Some((what, false)) => self.original(what),
            None => {}
        }
        asks
    }
    /// Use a key for the setting that waits for one. Escape keeps the old key,
    /// and Delete or Backspace leaves it without one.
    fn heard(&mut self, code: i32) -> bool {
        let Some(id) = self.listening.take() else {
            return false;
        };
        if code != 1 {
            let code = if matches!(code, 14 | 211) { 0 } else { code };
            let all: Vec<_> = self.plugins.all().collect();
            if let Err(e) = panel::key(&all, &mut self.choices, &id, code) {
                self.menu.say(e);
            }
            self.choose();
            self.keep_outside();
        }
        self.list_plugins();
        true
    }

    /// The mouse and keyboard, while the editor is open.
    fn edit_input(&mut self, block: &mut Block) -> Result<(), String> {
        let kind = block.int()?;
        if self.listening.is_some() {
            // The next key or button is for a plugin's setting.
            let (code, down) = match kind {
                1 => (-100, block.on()?),
                5 => (block.int()? - 100, block.on()?),
                3 => (block.int()?, true),
                0 => (0, false),
                _ => return Ok(()),
            };
            if down {
                self.heard(code);
            }
            if kind != 0 {
                return Ok(());
            }
        }
        let Some(Arrange { what, editor, .. }) = &mut self.arrange else {
            return Ok(());
        };
        let ui = match what {
            What::Hud => self.hud.parts().0,
            What::Menu => self.menu.parts().0,
        };
        match kind {
            0 => {
                let at = [block.num()?, block.num()?];
                editor.alt(block.on()?);
                editor.pointer_moved(ui, Some(at));
            }
            1 => {
                let (down, shift, ctrl) = (block.on()?, block.on()?, block.on()?);
                if down {
                    editor.pointer_down(ui, mods(ctrl, shift));
                } else {
                    editor.pointer_up(ui);
                }
            }
            // The middle button moves the canvas.
            5 => {
                let (button, down) = (block.int()?, block.on()?);
                if button == 2 {
                    editor.grab_canvas(down);
                } else if button == 1 && down {
                    editor.open_menu(ui);
                }
            }
            2 => {
                let (notches, shift, ctrl) = (block.num()?, block.on()?, block.on()?);
                editor.wheel(ui, 0., notches * -60., mods(ctrl, shift));
            }
            3 => {
                let (code, shift) = (block.int()?, block.on()?);
                let (ctrl, repeat) = (block.on()?, block.on()?);
                let letter = u32::try_from(block.int()?).ok().and_then(char::from_u32);
                let letter = letter.filter(|c| !c.is_control());
                if ctrl && letter_name(code) == Some("e") {
                    self.edited();
                } else if !ctrl
                    && editor.typing(ui)
                    && let Some(c) = letter
                {
                    editor.insert(ui, c.encode_utf8(&mut [0; 4]));
                } else if let Some(name) = key_name(code).or_else(|| letter_name(code)) {
                    editor.key(ui, name, mods(ctrl, shift), repeat);
                }
            }
            4 => editor.insert(ui, &block.text()?),
            _ => {}
        }
        Ok(())
    }

    /// Take these buttons and sticks for a controller's, for a test.
    #[cfg(not(feature = "opengl"))]
    pub fn pretend(&mut self, held: Option<(u32, [[f32; 2]; 2])>) {
        self.pad.pretend = held;
    }
    /// What the player does with a controller. 0 while there is none.
    pub fn sticks(&mut self, block: &mut Block) -> Result<i32, String> {
        let flags = block.int()?;
        let mut side = Side {
            aiming: flags & 1 != 0,
            menu: flags & 2 != 0,
            using: flags & 4 != 0,
            felt: Vec::new(),
        };
        for _ in 0..block.int()?.clamp(0, 16) {
            side.felt.push((block.int()? as usize, block.num()?));
        }
        let mut hints = Vec::new();
        for _ in 0..block.int()?.clamp(0, 16) {
            hints.push((block.int()?, block.text()?));
        }
        self.pad_keys.clear();
        self.shown.pad = Value::Null;
        self.menu.line.clear();
        let now = self.pad.read(&self.options, &side);
        self.menu.device = self.pad.device().filter(|_| now.is_some());
        let Some(now) = now else {
            self.menu.pad_types(false, false, 0, [0.; 2]);
            return Ok(0);
        };
        let device = self.menu.device.as_ref();
        if let Some(device) = device {
            self.options.pad_is(&device.make);
        }
        if self.pad.runs_low() && self.options.on("pad_low") {
            let said = "The controller's battery is almost empty.";
            self.book.announce(book::PLUGIN, said.into());
        }
        if !side.using {
        } else if side.menu {
            self.menu.line = hints;
        } else {
            let guide = self.options.on("pad_guide") && now.wheel.is_none();
            let guide = guide.then(|| pads::hints(&hints, &self.options, device, true));
            let wheel = now.wheel.map(|at| {
                let keys = self.menu.all_keys();
                pads::wheel(at, &self.options, &keys)
            });
            self.shown.pad = Value::map([
                ("guide", guide.unwrap_or_default()),
                ("wheel", wheel.unwrap_or_default()),
            ]);
        }
        let stick = device.map_or([0.; 2], |d| d.sticks[0]);
        let types = side.menu && side.using && self.options.on("pad_keys");
        let types = self
            .menu
            .pad_types(types, flags & 8 != 0, now.buttons, stick);
        // Plugins hear their keys here, and the game its own there.
        let all: Vec<_> = self.plugins.all().collect();
        let mut keys = Vec::new();
        for id in now.keys {
            match panel::named(&all, &id) {
                Some((about, setting)) => {
                    let code = self.choices.value(about, &setting.id).as_i64();
                    self.pad_keys.extend(code.map(|c| c as i32));
                }
                None => keys.push(id),
            }
        }
        block.rewind();
        let snap = i32::from(self.options.on("pad_snap"));
        block.put_int(i32::from(types) | snap << 1);
        block.put_int(now.buttons as i32);
        block.put_int(now.actions as i32);
        for n in now.pointer.into_iter().chain(now.turn).chain(now.by) {
            block.put_num(n);
        }
        block.put_int(keys.len() as i32);
        keys.iter().for_each(|k| block.put_text(k));
        Ok(1)
    }

    pub fn input(&mut self, block: &mut Block) -> Result<i32, String> {
        if self.arrange.is_some() {
            return self.edit_input(block).map(|()| 0);
        }
        match block.int()? {
            0 => {
                let at = [block.num()?, block.num()?];
                self.menu.pointer_moved(Some(at));
            }
            1 => {
                let down = block.on()?;
                if !(down && self.heard(-100)) {
                    self.menu.pointer(down);
                }
            }
            5 => {
                let (button, down) = (block.int()?, block.on()?);
                if down {
                    self.heard(button - 100);
                }
            }
            // Notches, and turning the wheel away from you is positive.
            2 => self.menu.wheel(block.num()? * -60.),
            3 => {
                let (code, shift) = (block.int()?, block.on()?);
                let (ctrl, repeat) = (block.on()?, block.on()?);
                let letter = u32::try_from(block.int()?).ok().and_then(char::from_u32);
                let quick = code & QUICK_KEY != 0;
                let code = code & !QUICK_KEY;
                if !repeat && self.heard(code) {
                    return Ok(0);
                }
                let app = self.menu.app();
                if !repeat
                    && !app.is_empty()
                    && !self.menu.typing()
                    && self
                        .openers()
                        .iter()
                        .any(|(k, id)| *k == code && *id == app)
                {
                    self.menu.key("app", shift, repeat);
                    return Ok(0);
                }
                if quick {
                    self.menu.key("quick", shift, repeat);
                    return Ok(0);
                }
                if ctrl && let Some(letter) = letter_name(code) {
                    match letter {
                        "e" if !repeat => self.edit(What::Menu),
                        _ => letter.chars().for_each(|c| self.menu.command(c)),
                    }
                } else if let Some(name) = key_name(code) {
                    self.menu.key(name, shift, repeat);
                } else if let Some(c) = letter.filter(|c| !c.is_control())
                    && self.menu.typing()
                {
                    self.menu.insert(c.encode_utf8(&mut [0; 4]));
                }
            }
            4 => self.menu.insert(&block.text()?),
            _ => {}
        }
        Ok(0)
    }

    /// Remember how long this frame took.
    fn time(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            let took = now.duration_since(last).as_secs_f32();
            // Longer than that, a menu or loading was in between.
            if took < 1. {
                self.times[self.frames as usize % FRAMES] = took * 1000.;
                self.frames = (self.frames + 1) & i32::MAX;
            }
        }
    }
    /// The game drew its own HUD. Show it to the plugins and draw theirs. The main menu
    /// calls this without a world while the HUD is edited there.
    pub fn hud(&mut self, block: &mut Block) -> Result<i32, String> {
        if !self.open {
            self.speed.plays();
            // `frame` does this while a menu is open, and isn't called without one.
            let now = self.start.elapsed().as_secs_f64();
            self.take_drops(now);
            self.renew(now);
            self.listen(now);
        }
        let size = [block.int()?, block.int()?].map(|n| n.clamp(0, 16384) as u32);
        // The HUD grows with the game's own and not with the desktop's scale.
        block.num()?;
        // One of the game's own pixels, first in the window's and then in ours.
        let pixel = block.num()?.clamp(0.25, 64.);
        // The editor can show how the HUD is on another screen.
        let editing = self.arrange.as_ref().filter(|a| a.what == What::Hud);
        let other = editing.and_then(|a| a.editor.screen_size());
        let home = self.open && self.homely;
        let some = home || editing.is_some_and(|a| a.editor.examples());
        let (size, pixel) = match other {
            Some(s) => (s, hud::pixel(s)),
            None => (size, pixel),
        };
        let dpi = hud::scale(pixel);
        let unit = pixel / dpi;
        let chat = [block.num()?, block.num()?];
        let mut look = Said {
            width: block.num()?,
            closed: block.num()?,
            open: block.num()?,
            scale: block.num()?,
            opacity: block.num()?,
            hidden: block.on()?,
            ..Said::default()
        };
        let (wide, rows) = (block.num()?, block.num()?);
        let own = Own {
            screen: size.map(|n| (n as f32 / pixel).ceil()),
            chat,
            board: if wide > 0. {
                [wide, rows * 9. + 10.]
            } else if self.arranges(What::Hud) {
                // Something to hold on to where there is no scoreboard.
                [96., 64.]
            } else {
                [0.; 2]
            },
            board_top: 0.,
        };
        let middle = (own.screen[1] / 2.).floor() + ((own.board[1] - 10.) / 3.).floor();
        let own = Own {
            board_top: middle - own.board[1],
            ..own
        };
        self.hud.measure(Gui {
            unit,
            chat: own.chat.map(|n| n * unit),
            board: own.board.map(|n| n * unit),
            board_top: own.board_top * unit,
            screen: own.screen,
            window: size.map(|n| n as f32 / dpi),
            scale: dpi,
        });
        self.spell();
        let mut say = None;
        if block.on()? {
            let count = block.int()?.clamp(0, 512);
            let mut held: Vec<_> = (0..count).map(|_| block.int()).collect::<Result<_, _>>()?;
            held.extend(self.pad_keys.iter().filter(|_| !self.open));
            let mut game = game(block)?;
            let seen = Seen {
                hurts: game.fight.hurts,
                hits: block.int()?,
                swings: block.int()?,
                struck: block.int()?,
                reach: block.num()?,
            };
            game.wheel.turned = block.int()?;
            let mined = block.int()?;
            game.act = Act::take(&mut block.bytes(long::<Act>())?);
            game.heard = Heard::take(&mut block.bytes(long::<Heard>())?);
            game.block = Seeing::take(&mut block.bytes(long::<Seeing>())?);
            game.extra = More::take(&mut block.bytes(long::<More>())?);
            game.around = Around::take(&mut block.bytes(long::<Around>())?);
            game.land = Land::take(&mut block.bytes(long::<Land>())?);
            game.got = Got::take(&mut block.bytes(long::<Got>())?);
            #[cfg(not(feature = "opengl"))]
            {
                game.duel = live::Duel::take(&mut block.bytes(long::<live::Duel>())?);
            }
            self.names = Wire::take(&mut block.bytes(long::<[Named; GOT]>())?);
            game.frames = Frames {
                count: self.frames,
                times: self.times,
            };
            game.card = self.card.now().unwrap_or_default();
            let now = self.start.elapsed().as_secs_f64();
            self.book.see(now, &mut game, seen);
            if self.plugins.changes().contains_key("hide_address") {
                game.server.address = Text::new("Hidden");
            }
            self.session.see(now, &game, mined);
            self.seen = game;
            self.save_book(false);
            let p = &game.player;
            self.shown.place = [p.x, p.y, p.z].map(|n| n.floor() as i32);
            self.shown.facing = facing(p.yaw);
            let address = || {
                (
                    game.server.address.str().into(),
                    game.server.ping.max(0) as u32,
                )
            };
            self.shown.server = (game.server.on != 0).then(address);
            self.hear_openers(&held, now);
            if let Some(id) = self.sky.shown().open.take() {
                self.opening = Some((id.into(), now));
            }
            say = self.book.say(&held, now).filter(|_| !self.safe);
            self.show_hypixel(now);
            say = self.sky.hypixel.say().or(say);
            if self.sky.hypixel.ends() {
                self.opening = Some((kestrel_sky::hypixel::ID.into(), now));
            }
            let seen = self.sky.seen();
            seen.sky = game.sky;
            seen.keys.clone_from(&held);
            self.plugins.submit(game, &held);
        }
        for problem in self.plugins.problems() {
            self.book.announce(book::PLUGIN, problem.clone());
            self.menu.say(problem);
        }
        let now = self.start.elapsed().as_secs_f64();
        if self.session.rings(now) {
            self.book.over(now, "Your timer is over.".into());
            if self.open {
                self.menu.mention("Your timer is over.");
            }
        }
        let aside: BTreeSet<_> = { self.plugins.all() }
            .filter(|a| a.group == PAUSE)
            .map(|a| a.id.clone())
            .collect();
        self.show_app();
        let on: Vec<_> = { self.plugins.all() }
            .filter(|a| home && self.choices.on(a))
            .map(|a| a.id.clone())
            .collect();
        // Nor does a readout that a server's rules keep at nothing.
        let stopped: Vec<_> = { self.plugins.all() }
            .filter(|a| self.book.stops(a).is_some_and(|s| s.all))
            .map(|a| a.id.clone())
            .collect();
        let (all, fresh) = self.plugins.shown();
        let quiet = all.iter().filter(|p| p.1.rows.is_empty());
        let mut quiet: Vec<_> = quiet.map(|p| p.0.clone()).collect();
        // They haven't seen a game yet in the main menu.
        quiet.extend(on.into_iter().filter(|id| !all.contains_key(id)));
        if fresh {
            let rows = all.iter().filter(|p| !p.1.rows.is_empty());
            let rows = rows.filter(|p| !aside.contains(p.0));
            let rows = rows.filter(|p| !stopped.contains(p.0));
            self.shown.plugins = rows.map(|(id, s)| (id.clone(), s.rows.clone())).collect();
            // Older themes know these two by their own names.
            self.shown.fps = self
                .shown
                .plugins
                .get("fps")
                .and_then(|r| match r.first()? {
                    Row::Text { value, .. } => value.parse().ok(),
                    _ => None,
                });
            self.shown.keys = self.shown.plugins.get("keystrokes").map(|rows| {
                let held = |key: &str| {
                    let is =
                        |r: &Row| matches!(r, Row::Key { name, down: true, .. } if name == key);
                    rows.iter().any(is)
                };
                Keys {
                    forward: held("forward"),
                    left: held("left"),
                    back: held("back"),
                    right: held("right"),
                    jump: held("jump"),
                }
            });
        }
        if fresh {
            let ours = self.shown.plugins.iter().filter(|p| self.sky.knows(p.0));
            self.sky_rows = ours.map(|(id, rows)| (id.clone(), rows.clone())).collect();
        }
        let drawn = kestrel_sky::DRAWN.map(|id| {
            let about = self.plugins.all().find(|a| a.id == id);
            let about = about.filter(|_| self.sky.shown().paints.contains_key(id))?;
            let wide = self.choices.value(about, "wide");
            // A large map or not, or how wide it is.
            let large = wide.as_bool().map(|large| if large { 200. } else { 120. });
            Some(large.or(wide.as_f64()).unwrap_or(120.))
        });
        if self.drawn != drawn {
            self.drawn = drawn;
            self.show_game();
        }
        for (id, [more, _]) in self.sky.all() {
            let mut rows = self.sky_rows.get(id).cloned().unwrap_or_default();
            rows.extend(more.iter().cloned());
            if rows.is_empty() {
                self.shown.plugins.remove(id);
            } else {
                quiet.retain(|q| q != id);
                self.shown.plugins.insert(id.into(), rows);
            }
        }
        if let Some(rows) = self.shown.plugins.get_mut(PICKUPS)
            && let Some(about) = self.plugins.all().find(|a| a.id == PICKUPS)
        {
            let on = |id| self.choices.value(about, id).as_bool() != Some(false);
            name(rows, &self.names, on("name"), on("rare"));
        }
        if let Some(rows) = self.shown.plugins.get_mut(OWN_TEXT)
            && let Some(about) = self.plugins.all().find(|a| a.id == OWN_TEXT)
        {
            // The plugin can't know the words, since it only sees numbers.
            let lines = ["line_1", "line_2", "line_3"].map(|l| self.choices.value(about, l));
            let lines = lines
                .iter()
                .filter_map(|l| l.as_str().filter(|l| !l.is_empty()));
            let row = |line: &str| Row::Text {
                label: String::new(),
                value: line.into(),
                unit: String::new(),
                tint: None,
            };
            *rows = lines.map(row).collect();
        }
        // Nor what the world or server counted. Without an answer yet, its zeros stay.
        let pinned = self.shown.game.field("pinned");
        if let Some(rows) = self.shown.plugins.get_mut(STATISTICS)
            && !pinned.list().is_empty()
        {
            let row = |one: &Value| Row::Text {
                label: one.field("name").text().to_string(),
                value: one.field("value").text().to_string(),
                unit: String::new(),
                tint: None,
            };
            *rows = pinned.list().iter().map(row).collect();
        }
        self.own_picture();
        self.show_discord();
        self.shown.calm = self.options.on("calm");
        self.shown.style = self.options.style();
        let obey = self.options.on("server_rules");
        if std::mem::replace(&mut self.book.obey, obey) != obey {
            self.list_plugins();
        }
        if std::mem::replace(&mut self.styled, self.options.revision) != self.options.revision {
            self.shown.looks = self.options.looks();
            // Colors that follow the theme change with it.
            let ink = self.shown.looks.get("").map(|l| l.field("text"));
            let ink = ink.and_then(|t| t.color()).unwrap_or([1.; 4]);
            let [r, g, b, _] = ink.map(|n| (n * 255.).round() as u8);
            if self.choices.follow(format!("#{r:02x}{g:02x}{b:02x}")) {
                self.choose();
                self.list_plugins();
            }
        }
        let now = self.start.elapsed().as_secs_f64();
        self.shown.speed = self.speed.panel(now, &self.options);
        self.shown.message = self.book.message(now).into();
        let mut changes = self.plugins.changes();
        changes.insert("quiet", self.quiet.into());
        changes.insert("quick_items", self.options.on("quick_items").into());
        changes.insert("match_view", self.options.on("match_view").into());
        changes.insert("up_down", self.options.num("up_down"));
        changes.insert("keep_cursor", self.options.on("keep_cursor").into());
        changes.insert("away_volume", self.options.num("away_volume") / 100.);
        let eyes = ["None", "Red", "Green", "Blue"];
        let eyes = { eyes.iter() }.position(|e| *e == self.options.text("color_eyes"));
        changes.insert("color_eyes", eyes.unwrap_or(0) as f32);
        changes.insert("color_help", self.options.num("color_help") / 100.);
        if self.book.strict().is_some() {
            changes.remove("look_around");
        }
        if self.options.on("calm") {
            changes.remove("hotbar_moves");
        }
        if self.book.guest().is_some() {
            changes.remove("free_camera");
            changes.remove("free_set");
        }
        // Sparrow's own light has this already.
        if !self.options.shaders() {
            let now = changes.entry("bright").or_insert(0.);
            *now = now.max(self.options.lens("fullbright"));
        }
        let on = |name: &str| changes.get(name).is_some_and(|v| *v > 0.);
        look.times = on("chat_times");
        look.clear = on("chat_clear");
        look.long = on("chat_long");
        look.compact = on("chat_compact");
        look.tabs = on("chat_tabs");
        look.faces = on("chat_faces");
        look.joins = on("chat_joins");
        look.awards = on("chat_awards");
        look.peek = on("chat_peek");
        look.stay = changes.get("chat_stay").map_or(10., |s| f64::from(*s));
        if self.book.called(now)
            && let Some(sound) = changes.get("chat_ring").copied().filter(|s| *s > 0.)
        {
            changes.insert("ring", sound);
        }
        self.book.see_chat(look);
        // The open chat has them all.
        let talking = self.viewing && self.menu.talking();
        self.shown.messages = if self.safe {
            Value::Null
        } else {
            self.book.messages((!talking).then_some(now))
        };
        self.menu.fact("messages", self.book.messages(None));
        if !size.contains(&0) {
            let now = self.start.elapsed().as_secs_f64();
            let logical = size.map(|n| n as f32 / dpi);
            if self.arranges(What::Hud) {
                // The editor draws it later, with the names of parts that have
                // nothing to show right now.
                let mut shown = self.shown.clone();
                if home {
                    shown.game = Value::map([]);
                }
                shown.game = sample(&shown.game, some);
                if some && !shown.media.truthy() {
                    shown.media = menu::value(
                        &json!({"title": "Name of the song", "artist": "Artist", "picture": "", "playing": true, "at": 0.4, "now": "1:12", "whole": "3:02"}),
                    );
                }
                if let Some(Arrange { editor, .. }) = &mut self.arrange {
                    editor.fact("examples", examples(quiet.iter().cloned()));
                }
                for id in quiet.into_iter().filter(|_| some) {
                    let mut plugins = self.plugins.all();
                    if let Some(p) = plugins.find(|p| p.id == id && p.hud()) {
                        let (label, value) = (String::new(), p.name.clone());
                        let row = Row::Text {
                            label,
                            value,
                            unit: String::new(),
                            tint: None,
                        };
                        shown.plugins.insert(id, vec![row]);
                    }
                }
                self.hud.feed(shown);
            } else if !home {
                let clear = self.clear();
                // Nobody sees more of it than this, and the game can be a lot faster.
                let laid = &mut self.laid;
                let fits = laid.dpi == dpi && (laid.glass || self.share.has_layer(size));
                let due = now - laid.at >= HUD_PACE || !fits || laid.glass;
                if due && self.hud.update(now, logical, self.shown.clone()) || !fits {
                    let glass = self.hud.needs_behind(dpi);
                    *laid = Laid {
                        at: now,
                        dpi,
                        glass,
                        old: true,
                    };
                }
                if !clear {
                    let hud = &mut self.hud;
                    if laid.glass {
                        self.share.over(size, |behind, output| {
                            hud.draw(dpi, size, Some(behind), output);
                        })?;
                    } else {
                        let draw = |to: &wgpu::TextureView| hud.draw(dpi, size, None, to);
                        self.share.layer(size, laid.old.then_some(draw))?;
                        laid.old = false;
                    }
                }
            }
        }

        block.rewind();
        // Without a place for them, the game's own parts stay where they are.
        let pieces = if self.safe {
            Vec::new()
        } else {
            self.hud.pieces()
        };
        for name in Own::NAMES {
            let (mut how, place) = own.place(name, unit, &pieces);
            if other.is_some() {
                how = 2;
            }
            if name == "chat" {
                how = match talking {
                    true if self.menu.talks() => 2,
                    // Clicks expect it where the game draws it.
                    true => 0,
                    false if !self.safe && self.hud.talks() => 2,
                    false => how,
                };
            }
            block.put_int(how);
            place.iter().for_each(|n| block.put_num(*n));
        }
        let mut watched = self.plugins.watched().to_vec();
        // Plugins for SkyBlock can have more settings than their code would get.
        watched.extend(self.sky.watched());
        watched.sort_unstable();
        watched.dedup();
        block.put_int(watched.len() as i32);
        watched.iter().for_each(|key| block.put_int(*key));
        block.put_int(changes.len() as i32);
        for (i, change) in CHANGES.iter().enumerate() {
            if let Some(value) = changes.get(change.0) {
                block.put_int(i as i32);
                block.put_num(*value);
            }
        }
        let new = wanted(self.hud.look(), &mut self.asked);
        block.put_text(&new.join("\n"));
        block.put_text(&say.unwrap_or_default());
        // What to count, which only the game can find by its name.
        let counter = self.plugins.all().find(|a| a.id == "item_counter");
        let wishes = counter.map(|a| self.choices.value(a, "items"));
        block.put_text(wishes.as_ref().and_then(|w| w.as_str()).unwrap_or_default());
        // The crosshair can be the player's own drawing, which a plugin can't hand over.
        let cross = self.plugins.all().find(|a| a.id == "crosshair");
        let drawing = cross.map(|a| self.choices.value(a, "drawing"));
        block.put_text(
            drawing
                .as_ref()
                .and_then(|d| d.as_str())
                .unwrap_or_default(),
        );
        let map = self.plugins.all().find(|a| a.id == "map");
        let map = map.is_some_and(|a| self.choices.on(a));
        let marks = if map || changes.get("marks") == Some(&1.) {
            self.seen.places.list.as_slice()
        } else {
            &[]
        };
        let marks = marks.iter().filter(|m| !m.name.str().is_empty());
        let marks = marks.map(|m| format!("{} {} {} {}\n", m.x, m.y, m.z, m.name.str()));
        block.put_text(&marks.collect::<String>());
        block.put_text(&self.book.moments());
        // The editor draws the HUD later, and these go over it.
        let pictures = if self.clear() || self.arranges(What::Hud) {
            Vec::new()
        } else {
            self.hud.pictures(dpi)
        };
        put_pictures(block, &pictures);
        let flags = [
            !self.safe && self.hud.lists_players(),
            !self.safe && self.hud.draws_all(),
            self.options.classic(),
            // The key for a plugin's screen went down.
            !self.open && self.opening.as_ref().is_some_and(|o| now - o.1 < OPENING),
            !self.safe && self.hud.covers(),
            // It can be laid over the next frames too.
            !self.laid.glass && !self.laid.old && !self.open,
        ];
        let bits = flags.iter().enumerate().map(|(i, on)| i32::from(*on) << i);
        Ok(bits.sum())
    }

    #[cfg(feature = "opengl")]
    /// Show the HUD as it was drawn last. Answers 0 if it needs what is behind it.
    pub fn laid(&mut self) -> Result<i32, String> {
        if self.laid.glass || self.laid.old || self.open {
            return Ok(0);
        }
        self.share.again()?;
        Ok(1)
    }

    pub fn frame(&mut self, block: &mut Block) -> Result<i32, String> {
        let size = [block.int()?, block.int()?].map(|n| n.clamp(0, 16384) as u32);
        let dpi = block.num()?.clamp(0.5, 8.);
        let kind = block.int()?;
        let open = kind != 0;
        let (player, mode) = (block.text()?, block.text()?);
        if size.contains(&0) {
            return Ok(self.wants());
        }
        self.size = size;
        let now = self.start.elapsed().as_secs_f64();
        let logical = size.map(|n| n as f32 / dpi);

        if open {
            self.spell();
        }
        if open && !self.open {
            self.menu.rewind();
            // The launcher may have changed plugins too.
            if self.choices.refresh() {
                self.choose();
            }
            self.list_plugins();
            self.list_profiles();
            self.book.look();
            self.show_book();
            self.show_speed();
            if kind == 2 && widgets::has(self.options.widgets(false), "goal") {
                self.menu.request("progress_check", vec!["look".into()]);
            }
            if let Some((id, when)) = self.opening.take()
                && now - when < OPENING
                && kind == 5
            {
                self.menu.open_app(&id, "key");
            }
        } else if open && self.listed != self.options.revision {
            self.show_profiles();
            self.show_speed();
        }
        if !open
            && self.open
            && let Err(e) = self.options.save()
        {
            self.menu.say(e);
        }
        self.open = open;
        self.viewing = kind == 4;
        self.paused = kind == 2;
        self.homely = kind == 1;
        self.show_widgets(now);
        self.show_accounts(&player);
        self.sky.hypixel.newer = cfg!(not(feature = "opengl"));
        self.sky.hypixel.player(&player);
        self.show_hypixel(now);
        self.take_drops(now);
        self.renew(now);
        self.save_book(!open && !self.book.failing());
        if open {
            self.show_card();
        }
        if open && let Some(chat) = self.book.chat_data() {
            self.menu.fact("chat_log", chat);
        }
        if !open {
            self.voice.at(String::new(), 0);
            self.edited();
        }
        if open {
            let info = Info {
                player,
                mode,
                seed: None,
                status: match kind {
                    1 => Status::Home,
                    3 => Status::Dead,
                    4 => Status::View,
                    5 => Status::Quick,
                    _ => Status::Paused,
                },
                game: GAME,
            };
            let before = self.options.revision;
            // Nothing but the landscape shows behind the HUD there.
            let bare = self.homely && self.arranges(What::Hud);
            self.menu.fact("on_hud", bare.into());
            let asks = if self.arrange.is_some() {
                self.menu.feed(now, &info, &self.options);
                Vec::new()
            } else {
                self.menu_work()
            };
            if self.arrange.is_some() {
                if bare {
                    let calm = self.options.on("calm");
                    self.menu.scenery(now, dpi, size, calm, info.status);
                    self.menu.update(now, logical, &info, &self.options);
                    let menu = &mut self.menu;
                    self.share
                        .over(size, |behind, output| menu.draw(dpi, size, behind, output))?;
                }
                self.arrange(now, dpi, size)?;
            } else {
                let calm = self.options.on("calm");
                self.menu.scenery(now, dpi, size, calm, info.status);
                self.menu.update(now, logical, &info, &self.options);
                if self.options.on("read_menus") {
                    let (words, pace) = (self.menu.parts().0.touched_spoken(), self.pace());
                    self.voice
                        .at(words.map_or(String::new(), |w| w.aloud()), pace);
                }
                let at = self.menu.split();
                self.compare
                    .plan(at, before != self.options.revision, self.again);
                self.again = false;
                let (menu, compare) = (&mut self.menu, &mut self.compare);
                let (device, queue) = (self.share.device.clone(), self.share.queue.clone());
                self.share.over(size, |behind, output| {
                    compare.draw(&device, &queue, behind.texture(), at);
                    menu.draw(dpi, size, behind, output);
                })?;
            }
            let mut answer = self.wants();
            for ask in asks {
                answer |= match ask {
                    Ask::Resume => RESUME,
                    Ask::Quit => QUIT,
                    Ask::Respawn => RESPAWN,
                    Ask::Save | Ask::Discard => 0,
                };
            }
            let new = wanted(self.menu.parts().0, &mut self.asked);
            if !new.is_empty() {
                self.menu.request("art", vec![new.join("\n").into()]);
            }
            if kind == 1 {
                self.home();
            }
            let options = self.options.take_changed();
            let options = options.into_iter().map(|(id, v)| json!(["option", id, v]));
            let asked = self.menu.take_requests();
            if asked.iter().any(|r| r.name == "exit") {
                self.save_book(true);
            }
            let asked = asked.into_iter().map(|r| {
                let name = std::iter::once(json!(r.name));
                name.chain(r.args).collect::<serde_json::Value>()
            });
            let all: Vec<_> = options.chain(asked).collect();
            block.rewind();
            if !all.is_empty() {
                answer |= ASKS;
                block.put_text(&serde_json::Value::from(all).to_string());
            }
            let pictures = if let Some(arrange) = &self.arrange {
                match arrange.what {
                    What::Hud => arrange.pictures(self.hud.pictures(1.), dpi),
                    What::Menu => Vec::new(),
                }
            } else {
                self.menu.pictures(dpi)
            };
            put_pictures(block, &pictures);
            return Ok(answer);
        }
        Ok(self.wants())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_follow_the_games_angles() {
        let all = [0., 90., 180., 270., -90., 720., 44.].map(facing);
        assert_eq!(
            all,
            ["south", "west", "north", "east", "east", "south", "south"]
        );
    }

    #[test]
    fn what_follows_the_game_in_the_block_is_not_taken_for_it() {
        let mut sent = Game::EMPTY;
        (sent.always.fps, sent.fight.hurts, sent.server.ping) = (240, 7, 31);
        let mut bytes = Vec::new();
        let to = &mut |b: &[u8]| bytes.extend_from_slice(b);
        sent.always.put(to);
        sent.keys.put(to);
        sent.player.put(to);
        sent.items.put(to);
        sent.world.put(to);
        sent.server.put(to);
        sent.fight.put(to);
        sent.aim.put(to);
        4321i32.put(to);
        let mut block = Block::new(&mut bytes);
        let read = game(&mut block).unwrap();
        assert_eq!((read.always.fps, read.fight.hurts), (240, 7));
        assert_eq!((read.server.ping, block.int()), (31, Ok(4321)));
    }

    #[test]
    fn picked_up_items_get_their_names() {
        let mut names = [Named::default(); 2];
        (names[0].id, names[0].color) = (322, 0x55ffff);
        names[0].name = Text::new("Golden Apple");
        let row = |id, unit: &str| Row::Item {
            id,
            kind: 0,
            left: 1.,
            value: "+2".into(),
            unit: unit.into(),
            tint: None,
        };
        let said = |shown, colored| {
            let mut rows = [row(322, ""), row(384, "XP")];
            name(&mut rows, &names, shown, colored);
            let said = |r: &Row| match r {
                Row::Item { unit, tint, .. } => (unit.clone(), *tint),
                _ => unreachable!(),
            };
            rows.each_ref().map(said)
        };
        let points = ("XP".to_string(), None);
        let apple = ("Golden Apple".to_string(), Some(0x55ffff));
        assert_eq!(said(true, true), [apple, points.clone()]);
        assert_eq!(said(false, false), [(String::new(), None), points]);
    }
}
