//! In-game menus. Their look comes from a theme's game.kui file.
use crate::{
    board::{board, flat},
    find::{Places, find, pick},
    hud::{Drawn, Paint, pictures},
    letters::FAMILY,
    options::{Options, Result},
    pads::{self, Device, Typed, Typer},
};
use kestrel_interface::{
    Contract, Theme, Ui, Value, Words,
    flight::{self, Flight, Moment},
    gpu::{LIVE, Renderer},
    theme::{Picture, decode_small, read_from},
    ui::{Pointer, Press},
};
use kestrel_store::cosmetics;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Read},
    path::Path,
    rc::Rc,
    sync::mpsc,
};

pub const FILE: &str = "game.kui";
const SCREEN: &str = "game";
/// Drawn above the items that the game puts into the first screen.
const ABOVE: &str = "over";
/// What a theme calls the key that opens and closes the quick menu.
const QUICK: &str = "quick";
pub const CONTRACT: Contract = Contract {
    data: &[
        "world",
        "status",
        "message",
        "undo",
        "options",
        "shader",
        "calm",
        "leave_ask",
        "solid",
        "style",
        // The look of the HUD, and the fonts that this computer has.
        "hud",
        "fonts",
        "familiar",
        "minecraft",
        "looks",
        "holding",
        "results",
        // For the quick menu, which opens while playing.
        "favorites",
        "favorite_ids",
        "recent",
        // The rest comes from the game.
        "home",
        "loading",
        "backdrop",
        "worlds",
        "trash",
        "servers",
        "keys",
        "keys_changed",
        "listening",
        // The keyboard and mouse with what each key does, on the page about them.
        "board",
        // The connected controller on its page, what its buttons do in the open screen, and
        // the rows of its keyboard while that is open.
        "pad",
        "pad_line",
        "pad_typing",
        "packs",
        "languages",
        "speakers",
        "here",
        // The place behind the main menu, and all places to go to.
        "stage",
        "places",
        "skins",
        // What shows without a place, and what hides the way to another one.
        "flight",
        "mist",
        // Whether the HUD is being edited in the main menu.
        "on_hud",
        "light",
        "plugins",
        "layout",
        // From the launcher that started this game. Empty without one.
        "profiles",
        "profile",
        "backups",
        "themes",
        "safe",
        // What is open while playing, such as a chest or a sign.
        "view",
        "tip",
        "pointer",
        "progress",
        "maker",
        // What Sparrow keeps for the player.
        "notes",
        "stats",
        "shots",
        "shot_large",
        "replays",
        // The one that plays now.
        "replay",
        "chat_log",
        "messages",
        "rules",
        "card",
        // Where the time goes, and which settings suit this computer.
        "speed",
        "advice",
        // The pause menu's widgets and what they show.
        "widgets",
        "session",
        // Who can play, for the main menu.
        "accounts",
        "media",
        // What the plugin whose own screen is open shows there.
        "app_data",
        // Hypixel's games, party and friends.
        "hypixel",
        // Friends, party and looks, in builds that know Sparrow's server.
        "online",
    ],
    actions: &[
        ("resume", 0),
        ("respawn", 0),
        ("quit", 0),
        ("save", 0),
        ("discard", 0),
        ("option_press", 1),
        ("option_choose", 2),
        ("option_slide", 2),
        ("shader_pack", 1),
        ("shader_preset", 1),
        ("options_reset", 0),
        ("option_type", 2),
        // A drawing, where it is touched from 0 to 1, and whether all quarters change.
        ("option_draw", 4),
        // The same with a circle around where the stroke began.
        ("option_circle", 4),
        ("option_reset", 1),
        ("favorite", 1),
        // Compare with the world as it is now.
        ("compare_again", 0),
        ("look_undo", 0),
        ("look_save", 0),
        ("look_new", 0),
        ("look_rename", 1),
        ("look_delete", 0),
        ("message_clear", 0),
        // The game carries these out. See `Request`.
        ("exit", 0),
        ("copy", 2),
        ("home_go", 1),
        ("home_step", 1),
        ("home_play", 1),
        ("skin_page", 0),
        ("account_page", 0),
        ("account_use", 1),
        ("account_add", 0),
        ("account_cancel", 0),
        ("skin_find", 1),
        ("skin_file", 0),
        ("skin_try", 1),
        ("skin_undo", 0),
        ("skin_wear", 0),
        ("world_play", 1),
        ("world_create", 10),
        ("world_rename", 2),
        ("world_delete", 1),
        ("world_erase", 1),
        ("world_restore", 1),
        ("trash_erase", 1),
        ("place_star", 1),
        ("world_copy", 1),
        ("world_backup", 1),
        ("world_folder", 1),
        ("trash_folder", 0),
        ("server_join", 1),
        ("server_add", 1),
        ("server_edit", 3),
        ("server_packs", 2),
        ("server_move", 2),
        ("server_remove", 1),
        ("server_restore", 0),
        ("servers_check", 0),
        ("key_listen", 1),
        // Gives something the key with this number, or none with 0.
        ("key_put", 2),
        ("key_reset", 1),
        ("keys_reset", 0),
        // What a button of the controller or a part of its radial menu does.
        ("pad_bind", 2),
        ("pad_own", 1),
        ("pad_measure", 0),
        ("pad_use", 1),
        ("pack_use", 2),
        ("pack_move", 2),
        ("packs_folder", 0),
        ("language_use", 1),
        ("sound_use", 1),
        ("here_level", 1),
        ("here_rule", 2),
        ("here_packs", 1),
        ("here_open", 0),
        ("plugin_set", 2),
        ("plugin_reset", 1),
        ("hud_arrange", 0),
        ("hud_original", 0),
        ("hud_theme", 1),
        ("hud_make", 0),
        ("hud_rename", 1),
        ("hud_delete", 0),
        ("hud_colors", 2),
        ("hud_font", 2),
        ("hud_mix", 1),
        ("hud_plugin", 2),
        ("hud_same", 0),
        ("hud_share", 1),
        ("menu_edit", 0),
        ("menu_original", 0),
        ("profile_use", 1),
        ("profile_backup", 0),
        ("profile_new", 1),
        ("profile_duplicate", 2),
        ("profile_rename", 2),
        ("profile_remove", 1),
        ("profile_restore", 1),
        ("profile_unsave", 1),
        ("profile_theme", 1),
        // For what is open while playing.
        ("view_close", 0),
        ("view_press", 1),
        ("view_text", 2),
        ("view_send", 1),
        ("view_scroll", 1),
        ("progress_check", 0),
        ("here_delete", 1),
        ("maker_open", 2),
        ("maker_add", 1),
        ("maker_layer", 2),
        ("maker_move", 2),
        ("maker_slide", 2),
        ("maker_flip", 1),
        ("maker_reset", 1),
        ("maker_random", 0),
        ("note_write", 2),
        ("note_mark", 1),
        ("note_unmark", 2),
        ("stats_clear", 0),
        ("chat_find", 2),
        ("chat_older", 0),
        ("chat_picture", 0),
        ("chat_hide", 2),
        ("chat_unhide", 2),
        ("shots_more", 0),
        ("shots_folder", 0),
        ("shot_show", 1),
        ("shot_copy", 1),
        ("shot_delete", 1),
        ("shot_folder", 1),
        ("replay_watch", 1),
        // The last moment of a kind, such as a death.
        ("replay_moment", 2),
        ("replay_delete", 1),
        ("replays_folder", 0),
        // For the one that plays: a place from 0 to 1, and seconds from here.
        ("replay_pause", 0),
        ("replay_go", 1),
        ("replay_skip", 1),
        // One of its moments, by its number.
        ("replay_to", 1),
        ("replay_speed", 1),
        ("replay_follow", 1),
        // Keep the camera's place now, or forget all of them with false.
        ("replay_view", 1),
        ("replay_along", 0),
        ("replay_film", 0),
        ("rules_use", 1),
        ("rule_here", 2),
        ("rule_remove", 1),
        ("speed_lower", 0),
        ("speed_use", 0),
        ("speed_record", 0),
        ("speed_save", 0),
        ("widget_add", 1),
        ("widget_remove", 1),
        ("widget_restore", 0),
        ("widget_size", 1),
        ("widget_move", 2),
        ("widget_press", 2),
        ("app_press", 3),
        ("online_do", 2),
        ("app_again", 1),
        ("colors_theme", 0),
        ("colors_restore", 0),
        ("timer_add", 1),
        ("media_do", 2),
    ],
};
/// What the game can tell the menu. Anything else in its message is ignored.
const FACTS: &[&str] = &[
    "home",
    "loading",
    "backdrop",
    "worlds",
    "trash",
    "servers",
    "keys",
    "keys_changed",
    "listening",
    "packs",
    "languages",
    "speakers",
    "here",
    "stage",
    "places",
    "skins",
    "view",
    "tip",
    "progress",
    "maker",
    "replay",
    "online",
];
const MESSAGE_SECONDS: f64 = 9.;
/// Screenshots of a large screen can take this much.
const PICTURE_LIMIT: u64 = 64 << 20;
/// Pictures of worlds are shown as large as the window.
pub const WHOLE: [u32; 2] = [2560, 1600];
const SMALL: [u32; 2] = [480, 300];
pub(crate) const SHIPPED: &[(&str, &[u8])] = &[
    ("hud.kui", include_bytes!("../../../themes/kestrel/hud.kui")),
    (FILE, include_bytes!("../../../themes/kestrel/game.kui")),
    (
        "Manrope.ttf",
        include_bytes!("../../../themes/kestrel/Manrope.ttf"),
    ),
    (
        "Jersey10-Regular.ttf",
        include_bytes!("../../../themes/kestrel/Jersey10-Regular.ttf"),
    ),
    (
        "Jersey15-Regular.ttf",
        include_bytes!("../../../themes/kestrel/Jersey15-Regular.ttf"),
    ),
    (
        "hypixel-arcade.png",
        include_bytes!("../../../themes/kestrel/hypixel-arcade.png"),
    ),
    (
        "hypixel-bedwars.png",
        include_bytes!("../../../themes/kestrel/hypixel-bedwars.png"),
    ),
    (
        "hypixel-build.png",
        include_bytes!("../../../themes/kestrel/hypixel-build.png"),
    ),
    (
        "hypixel-duels.png",
        include_bytes!("../../../themes/kestrel/hypixel-duels.png"),
    ),
    (
        "hypixel-murder.png",
        include_bytes!("../../../themes/kestrel/hypixel-murder.png"),
    ),
    (
        "hypixel-pit.png",
        include_bytes!("../../../themes/kestrel/hypixel-pit.png"),
    ),
    (
        "hypixel-skyblock.png",
        include_bytes!("../../../themes/kestrel/hypixel-skyblock.png"),
    ),
    (
        "hypixel-skywars.png",
        include_bytes!("../../../themes/kestrel/hypixel-skywars.png"),
    ),
    (
        "look-cape-chess.png",
        include_bytes!("../../../themes/kestrel/look-cape-chess.png"),
    ),
    (
        "look-cape-ember.png",
        include_bytes!("../../../themes/kestrel/look-cape-ember.png"),
    ),
    (
        "look-cape-harbor.png",
        include_bytes!("../../../themes/kestrel/look-cape-harbor.png"),
    ),
    (
        "look-cape-kestrel.png",
        include_bytes!("../../../themes/kestrel/look-cape-kestrel.png"),
    ),
    (
        "look-cape-lantern.png",
        include_bytes!("../../../themes/kestrel/look-cape-lantern.png"),
    ),
    (
        "look-cape-moss.png",
        include_bytes!("../../../themes/kestrel/look-cape-moss.png"),
    ),
    (
        "look-cape-night.png",
        include_bytes!("../../../themes/kestrel/look-cape-night.png"),
    ),
    (
        "look-cape-snow.png",
        include_bytes!("../../../themes/kestrel/look-cape-snow.png"),
    ),
    (
        "look-hat-crown.png",
        include_bytes!("../../../themes/kestrel/look-hat-crown.png"),
    ),
    (
        "look-hat-lantern.png",
        include_bytes!("../../../themes/kestrel/look-hat-lantern.png"),
    ),
    (
        "look-hat-straw.png",
        include_bytes!("../../../themes/kestrel/look-hat-straw.png"),
    ),
    (
        "look-hat-top.png",
        include_bytes!("../../../themes/kestrel/look-hat-top.png"),
    ),
    (
        "look-wings-dove.png",
        include_bytes!("../../../themes/kestrel/look-wings-dove.png"),
    ),
    (
        "look-wings-kestrel.png",
        include_bytes!("../../../themes/kestrel/look-wings-kestrel.png"),
    ),
    (
        "look-wings-moth.png",
        include_bytes!("../../../themes/kestrel/look-wings-moth.png"),
    ),
    (
        "look-wings-raven.png",
        include_bytes!("../../../themes/kestrel/look-wings-raven.png"),
    ),
];

/// What only the game itself can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Resume,
    Respawn,
    Quit,
    Save,
    Discard,
}

/// Something a theme asked for that depends on the game, by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub name: String,
    pub args: Vec<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Nobody has played yet since the game opened.
    #[default]
    Ready,
    Paused,
    /// No world is open and the main menu shows.
    Home,
    Dead,
    /// Typed commands are being read in the terminal.
    Terminal,
    SaveFailed,
    /// Something of the game's is open while playing. `view` says what.
    View,
    /// The quick menu, while the game goes on.
    Quick,
}

/// What the menu shows about the open world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub player: String,
    pub mode: String,
    pub seed: Option<i64>,
    pub status: Status,
    /// Which Minecraft this is, such as "1.8.9".
    pub game: &'static str,
}

pub struct Menu {
    ui: Ui,
    renderer: Renderer,
    /// What shows above the game's items, and what draws it.
    above: Option<(Ui, Renderer)>,
    /// The code of Minecraft's language, such as "de_DE".
    language: std::rc::Rc<str>,
    /// The controller in use, if one is connected.
    pub device: Option<Device>,
    /// What its buttons do in the open screen. See `pads::hints`.
    pub line: Vec<(i32, String)>,
    hand: Hand,
    pointer: [f32; 2],
    message: String,
    /// Whether Sparrow can draw the world here, so its looks have an effect.
    pub looks: bool,
    facts: BTreeMap<String, Value>,
    /// A world that `message` can bring back.
    undo: String,
    players: Option<Value>,
    /// When the message goes away on its own.
    until: Option<f64>,
    requests: Vec<Request>,
    pictures: (mpsc::Sender<Loaded>, mpsc::Receiver<Loaded>),
    asked: BTreeSet<String>,
    /// How many large pictures were asked for.
    larges: u32,
    /// The setting whose slider is being dragged.
    holding: String,
    /// The last press of the mouse button drew something already.
    drew: bool,
    down: bool,
    now: f64,
    zoom: f32,
    /// Whether the theme has a quick menu.
    quick: bool,
    /// Recently changed settings, as they were when the menu opened. The list
    /// must not move while someone uses it.
    recent: Option<Vec<String>>,
    toggled: bool,
    /// The flight that shows where no place does: its size in cells, when it was drawn
    /// and the name of its picture.
    flight: Option<(Flight, f64, String)>,
    /// The light on the way into a world and out again.
    glow: Option<Glow>,
    /// How far the mist is closed, whether it is a dark one, and its size in cells.
    mist: (f64, bool, [u32; 2]),
    /// How many moving pictures there were.
    moved: u32,
}
type Loaded = (String, Option<Picture>);

/// The bird with its lantern, over a way or a lost connection.
#[derive(Clone, Default)]
struct Glow {
    /// The way as the game calls it, or "lost".
    way: String,
    /// The game's portal shows this one, so only the words need to know how far it is.
    portal: bool,
    since: f64,
    drawn: f64,
    /// How far it is. The game says so in steps, and the light glides.
    at: f64,
    /// Where the bird is, from 0 to 1.
    x: Option<f64>,
    lit: f64,
    /// When it was there, or when a lost connection came back.
    done: Option<f64>,
    /// When nothing was left to wait for.
    gone: Option<f64>,
}
/// From 0 to 1 while `t` goes from `a` to `b`, without a corner at the ends.
fn ease(t: f64, a: f64, b: f64) -> f64 {
    let t = ((t - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Game messages are JSON. Themes see them as ordinary values.
pub fn value(json: &serde_json::Value) -> Value {
    use serde_json::Value as Json;
    match json {
        Json::Null => Value::Null,
        Json::Bool(b) => (*b).into(),
        Json::Number(n) => n.as_f64().unwrap_or(0.).into(),
        Json::String(s) => s.as_str().into(),
        Json::Array(list) => list.iter().map(value).collect(),
        Json::Object(map) => {
            let entries = map.iter().map(|(k, v)| match v {
                Json::String(s) if k == "color" => (k.clone(), color(s)),
                _ => (k.clone(), value(v)),
            });
            Value::Map(Rc::new(entries.collect()))
        }
    }
}
/// Text from the game can have colors, written like #a0b1c2.
fn color(text: &str) -> Value {
    let number = text.strip_prefix('#').filter(|t| t.len() == 6);
    let number = number.and_then(|t| u32::from_str_radix(t, 16).ok());
    number.map_or(Value::Null, |n| {
        let [_, r, g, b] = n.to_be_bytes().map(|c| f32::from(c) / 255.);
        Value::Color([r, g, b, 1.])
    })
}
fn json(value: &Value) -> serde_json::Value {
    match value {
        Value::Bool(b) => (*b).into(),
        Value::Num(n) => (*n).into(),
        v => v.text().as_ref().into(),
    }
}

pub fn load_picture(path: &str, most: [u32; 2]) -> Option<Picture> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(PICTURE_LIMIT).read_to_end(&mut bytes).ok()?;
    decode_small(&bytes, most).ok()
}

fn read_shipped(name: &str) -> io::Result<Vec<u8>> {
    let file = SHIPPED.iter().find(|f| f.0 == name);
    file.map(|f| f.1.to_vec())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}
/// A file for the game from a theme's folder, or Sparrow's if it isn't there.
pub fn read(folder: Option<&Path>, name: &str) -> io::Result<Vec<u8>> {
    match folder.map(|f| read_from(f, name)) {
        Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => read_shipped(name),
        Some(found) => found,
        None => read_shipped(name),
    }
}
/// What Sparrow comes with.
pub fn original(file: &str) -> &'static str {
    let found = SHIPPED.iter().find(|f| f.0 == file);
    found.map_or("", |f| std::str::from_utf8(f.1).unwrap_or_default())
}

/// Whether the game could use this text as one of its files.
/// `folder` has the pictures it uses.
pub fn check(folder: Option<&Path>, file: &str, text: &str) -> Result<()> {
    let (screen, contract) = match file {
        crate::hud::FILE => (crate::hud::SCREEN, crate::hud::CONTRACT),
        _ => (SCREEN, CONTRACT),
    };
    let own = |name: &str| match name == file {
        true => Ok(text.as_bytes().to_vec()),
        false => read(folder, name),
    };
    let theme = Theme::load_file(file, own, contract)?;
    let fine = theme.has_screen(screen);
    fine.then_some(())
        .ok_or_else(|| format!("{file} needs a screen called {screen}."))
}

fn shipped(file: &str, contract: Contract) -> Result<Theme> {
    Theme::load_file(file, read_shipped, contract)
}

/// Load one of a theme's in-game files. Themes without it use Sparrow's.
pub(crate) fn load(
    folder: Option<&Path>,
    file: &str,
    screen: &str,
    contract: Contract,
) -> Result<(Theme, String)> {
    let Some(folder) = folder.filter(|f| f.join(file).is_file()) else {
        return Ok((shipped(file, contract)?, String::new()));
    };
    match Theme::load_file(file, |name| read(Some(folder), name), contract) {
        Ok(theme) if theme.has_screen(screen) => Ok((theme, String::new())),
        Ok(_) => Ok((
            shipped(file, contract)?,
            format!("{file} needs a screen called {screen}."),
        )),
        Err(e) => Ok((shipped(file, contract)?, e)),
    }
}
fn theme(folder: Option<&Path>) -> Result<(Theme, String)> {
    load(folder, FILE, SCREEN, CONTRACT)
}

/// The theme folder Sparrow's launcher chose, when it started this game.
pub fn chosen_theme() -> Option<std::path::PathBuf> {
    let file = std::env::var_os("KESTREL_LAUNCH")?;
    let bytes = std::fs::read(file).ok()?;
    let details: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    Some(details.get("theme")?.as_str()?.into())
}

fn data(
    info: &Info,
    message: &str,
    options: &Options,
) -> std::collections::BTreeMap<String, Value> {
    let status = match info.status {
        Status::Ready => "ready",
        Status::Paused => "paused",
        Status::Home => "home",
        Status::Dead => "dead",
        Status::Terminal => "terminal",
        Status::SaveFailed => "save_failed",
        Status::View => "view",
        Status::Quick => "quick",
    };
    let seed = info.seed.map_or(String::new(), |s| s.to_string());
    let world = Value::map([
        ("player", info.player.as_str().into()),
        ("mode", info.mode.as_str().into()),
        ("seed", seed.as_str().into()),
    ]);
    let own = [
        ("world".into(), world),
        ("status".into(), status.into()),
        ("message".into(), message.into()),
        ("looks".into(), true.into()),
        // Every menu is solid now. Older themes ask.
        ("solid".into(), true.into()),
        ("style".into(), options.style()),
        ("familiar".into(), options.on("mc_menus").into()),
        ("minecraft".into(), info.game.into()),
        ("undo".into(), "".into()),
        ("holding".into(), "".into()),
        ("results".into(), Value::Null),
        ("favorites".into(), Value::Null),
        ("favorite_ids".into(), Value::Null),
        ("recent".into(), Value::Null),
        ("board".into(), Value::Null),
    ];
    let missing = FACTS.iter().map(|f| (f.to_string(), Value::Null));
    let own = missing.chain(own);
    own.into_iter().chain(options.data()).collect()
}

/// What each key does, for the one page that shows it.
/// The keyboard or the controller with what everything on it does, on the page about it.
fn keyboard(
    ui: &Ui,
    shown: &mut BTreeMap<String, Value>,
    options: &Options,
    device: Option<&Device>,
) {
    let part = |name: &str| shown.get(name).cloned().unwrap_or_default();
    let (keys, plugins) = (part("keys"), part("plugins"));
    match &*ui.state("page").text() {
        "controls" => shown.insert("board".into(), board(&keys, &plugins)),
        "pad" => {
            let all = flat(&keys, &plugins);
            shown.insert("pad".into(), pads::page(device, options, &all))
        }
        _ => None,
    };
}

/// Typing with a controller.
#[derive(Default)]
struct Hand {
    typer: Typer,
    open: bool,
    /// The player closed it, so it stays away from this field.
    shut: bool,
    held: u32,
    /// When a held button goes on by itself.
    next: f64,
}

impl Menu {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: wgpu::TextureFormat,
        folder: Option<&Path>,
        options: &Options,
    ) -> Result<Self> {
        let (theme, message) = theme(folder)?;
        let first = data(&Info::default(), &message, options);
        let theme = Rc::new(theme);
        let quick = theme.has_key(QUICK);
        let above = theme.has_screen(ABOVE).then(|| {
            let ui = Ui::new(theme.clone(), ABOVE, first.clone(), &Default::default());
            (ui, Renderer::new(device, queue, output))
        });
        Ok(Self {
            ui: Ui::new(theme, SCREEN, first, &Default::default()),
            renderer: Renderer::new(device, queue, output),
            above,
            language: "".into(),
            device: None,
            line: Vec::new(),
            hand: Hand::default(),
            pointer: [0.; 2],
            message,
            looks: true,
            facts: BTreeMap::new(),
            undo: String::new(),
            players: None,
            until: None,
            requests: Vec::new(),
            pictures: mpsc::channel(),
            asked: BTreeSet::new(),
            larges: 0,
            holding: String::new(),
            drew: false,
            down: false,
            now: 0.,
            zoom: 1.,
            quick,
            recent: None,
            toggled: false,
            flight: None,
            glow: None,
            mist: Default::default(),
            moved: 0,
        })
    }

    /// What an editor works on, and how large the page is drawn.
    pub fn parts(&mut self) -> (&mut Ui, &mut Renderer, f32) {
        (&mut self.ui, &mut self.renderer, self.zoom)
    }
    /// Load the look again, from another folder or a changed file.
    pub fn reload(&mut self, folder: Option<&Path>) -> Result<()> {
        let (theme, message) = theme(folder)?;
        let theme = Rc::new(theme);
        self.quick = theme.has_key(QUICK);
        self.above = self.above.take().filter(|_| theme.has_screen(ABOVE));
        if let Some((above, _)) = &mut self.above {
            above.change_theme(theme.clone());
        }
        self.ui.change_theme(theme);
        self.message = message;
        Ok(())
    }
    pub fn say(&mut self, message: impl Into<String>) {
        self.message = message.into();
    }
    /// A message that goes away by itself.
    pub fn mention(&mut self, message: impl Into<String>) {
        self.message = message.into();
        self.undo.clear();
        self.until = Some(self.now + MESSAGE_SECONDS);
    }
    /// The same, for something that `what` in the theme can undo.
    pub fn undoable(&mut self, message: impl Into<String>, what: &str) {
        self.mention(message);
        self.undo = what.into();
    }
    pub fn message(&self) -> &str {
        &self.message
    }
    /// News from the game as a JSON object. Parts it leaves out stay as they
    /// were. `options` holds the game's settings and `say` a message.
    pub fn tell(&mut self, news: &str, options: &mut Options) -> Result<()> {
        let news: serde_json::Value = serde_json::from_str(news).map_err(|e| e.to_string())?;
        let Some(news) = news.as_object() else {
            return Err("The game's message isn't an object.".into());
        };
        if let Some(values) = news.get("options").and_then(|o| o.as_object()) {
            options.adopt(values);
        }
        if let Some(text) = news.get("say").and_then(|s| s.as_str()) {
            self.mention(text);
            let undo = news.get("undo").and_then(|u| u.as_str());
            self.undo = undo.unwrap_or_default().into();
        }
        if let Some(page) = news.get("page").and_then(|p| p.as_str()) {
            self.ui.set_state("page", page.into());
        }
        // Text that the game puts into the theme's own fields.
        for (name, to) in news
            .get("set")
            .and_then(|s| s.as_object())
            .into_iter()
            .flatten()
        {
            self.ui.set_state(name, value(to));
            if let Some((above, _)) = &mut self.above {
                above.set_state(name, value(to));
            }
        }
        for name in FACTS {
            if let Some(fact) = news.get(*name) {
                self.fact(name, value(fact));
            }
        }
        if let Some(all) = news.get("players") {
            self.players = Some(value(all));
        }
        let own = news.get("online").and_then(|o| o["own"].as_array());
        for one in own.into_iter().flatten() {
            let one = one["id"].as_str().and_then(cosmetics::get);
            if let Some(one) = one.filter(|c| !self.asked.contains(&c.id)) {
                self.asked.insert(one.id.clone());
                if let Ok(picture) = decode_small(&one.picture(), SMALL) {
                    self.ui.set_picture(&one.id, Rc::new(picture));
                }
            }
        }
        self.look_for_pictures();
        Ok(())
    }
    /// The player list, when the game sent a new one. The HUD shows it.
    pub fn take_players(&mut self) -> Option<Value> {
        self.players.take()
    }
    /// Read new world pictures without holding up the game.
    fn look_for_pictures(&mut self) {
        let worlds = self.facts.get("worlds").cloned().unwrap_or_default();
        let named = worlds.list().iter().map(|w| w.field("picture").text());
        let first = self.facts.get("backdrop").map(Value::text);
        let places = self.facts.get("places").cloned().unwrap_or_default();
        let places = places.list().iter().map(|p| p.field("picture").text());
        let servers = self.facts.get("servers").cloned().unwrap_or_default();
        let of = |s: &Value| [s.field("picture").text(), s.field("icon").text()];
        let servers = servers.list().iter().flat_map(of);
        let packs = self.facts.get("packs").cloned().unwrap_or_default();
        let packs = packs.list().iter().map(|p| p.field("picture").text());
        let skins = self.facts.get("skins").cloned().unwrap_or_default();
        let (skins, face) = (skins.field("all"), skins.field("face"));
        let skins = skins.list().iter().map(|s| s.field("picture").text());
        let accounts = self.facts.get("accounts").cloned().unwrap_or_default();
        let accounts = accounts.field("list");
        let accounts = accounts.list().iter().map(|a| a.field("face").text());
        let all: Vec<_> = first
            .into_iter()
            .chain(named)
            .chain(places)
            .chain(servers)
            .chain(packs)
            .chain(skins)
            .chain([face.text()])
            .chain(accounts)
            .collect();
        let all = all.iter().map(|n| n.to_string()).collect();
        self.load(all, WHOLE);
    }
    /// Small pictures of screenshots, each a path, a | and its time.
    pub fn shots(&mut self, all: Vec<String>) {
        self.load(all, SMALL);
    }
    /// One screenshot as large as it gets, under a name for the theme.
    pub fn large(&mut self, path: &str) -> String {
        self.larges += 1;
        let name = format!("{LIVE}shot {}", self.larges);
        let (send, path, to) = (self.pictures.0.clone(), path.to_string(), name.clone());
        std::thread::spawn(move || send.send((to, load_picture(&path, WHOLE))));
        name
    }
    /// Show a picture that didn't come from a file.
    pub fn show_picture(&mut self, name: &str, picture: std::sync::Arc<Picture>) {
        self.ui.set_picture(name, Rc::new(Picture::clone(&picture)));
    }
    fn load(&mut self, all: Vec<String>, most: [u32; 2]) {
        let mut new = all;
        new.retain(|name| !name.is_empty() && self.asked.insert(name.clone()));
        if new.is_empty() {
            return;
        }
        let send = self.pictures.0.clone();
        std::thread::spawn(move || {
            for name in new {
                // The part after | tells an old picture from a new one.
                let path = name.split('|').next().unwrap_or_default();
                let picture = load_picture(path, most);
                if send.send((name, picture)).is_err() {
                    return;
                }
            }
        });
    }
    /// Where the theme wants the camera of the main menu. It says so in `home_view`.
    pub fn home_view(&self) -> String {
        self.ui.named("home_view").text().to_string()
    }
    /// Where the theme shows the world from before a change left of the one now,
    /// from 0 to 1 of the window. It says so in `split_at`, which is below 0
    /// while there is nothing to compare, and empty on every other page.
    pub fn split(&self) -> Option<f64> {
        self.ui.named("split_at").num()
    }
    /// Whether the theme wants no HUD behind this menu. It says so in `hud_hidden`.
    pub fn hides_hud(&self) -> bool {
        self.ui.named("hud_hidden").truthy()
    }
    /// The game's own letters, for showing what the HUD looks like with them.
    pub fn letters(&mut self, files: Vec<Vec<u8>>) {
        self.ui.set_font(FAMILY, files);
    }
    /// Values that whoever runs the menu keeps itself, such as the plugins.
    pub fn fact(&mut self, name: &str, value: Value) {
        // Sparrow speaks the language that Minecraft is set to.
        if name == "languages" {
            let on = value.list().iter().find(|l| l.field("on").truthy());
            let code = on.map(|l| l.field("id").text()).unwrap_or_default();
            if self.language != code {
                let words = Words::of(&code);
                if let Some((above, _)) = &mut self.above {
                    above.words = words.clone();
                }
                self.ui.words = words;
                self.language = code;
            }
        }
        self.facts.insert(name.into(), value);
    }
    /// What the game still has to do for the player.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Go back to the first page, for the next time the menu opens.
    pub fn rewind(&mut self) {
        self.holding.clear();
        self.down = false;
        self.recent = None;
        self.ui.set_state("query", "".into());
        self.ui.set_state("page", "".into());
        self.ui.set_state("asking", "".into());
        self.ui.forget_heard();
        self.ui.pointer_moved(None);
        // Everything goes, so the menu starts at its top with its own focus.
        self.ui.set_datum("status", "closed".into());
        self.ui.update(self.now, [1280., 720.]);
    }

    /// Whether this is what hides the place behind the menu.
    fn veiled(&self, with: &str) -> bool {
        let stage = self.facts.get("stage");
        stage.is_some_and(|s| &*s.field("veil").text() == with)
    }

    /// The light over a way or a lost connection. See [`flight::way`].
    fn glow(&mut self, now: f64, dpi: f32, size: [u32; 2], calm: bool, status: Status) {
        let view = self.facts.get("view").filter(|_| status == Status::View);
        let view = view.cloned().unwrap_or_default();
        let way = match &*view.field("kind").text() {
            "wait" if !view.field("quiet").truthy() => view.field("way").text().to_string(),
            // The portal opens first, if the player came through one.
            "lost" if !self.veiled("portal") => "lost".to_string(),
            _ => String::new(),
        };
        // Nobody saw the end of this one, because the player was in the game by then.
        if way.is_empty() && self.glow.as_ref().is_some_and(|g| now - g.drawn > 1.) {
            self.glow = None;
            self.fact("light", Value::Null);
        }
        if !self.ui.theme().uses("light") || way.is_empty() && self.glow.is_none() {
            return;
        }
        let mut g = match self.glow.take() {
            // Another way begins where the last one was still ending.
            Some(g) if way.is_empty() || g.way == way => g,
            _ => Glow {
                way: way.clone(),
                since: now,
                drawn: now - 1.,
                ..Glow::default()
            },
        };
        if way.is_empty() {
            g.gone.get_or_insert(now);
        } else {
            g.gone = None;
        }
        let out = g.gone.map_or(0., |t| now - t);
        if out > 0.8 {
            self.fact("light", Value::Null);
            return;
        }
        if now - g.drawn < if calm { 0.2 } else { 0.016 } {
            self.glow = Some(g);
            return;
        }
        let dt = (now - g.drawn).clamp(0., 0.2);
        g.drawn = now;
        let lost = g.way == "lost";
        if !way.is_empty() {
            g.portal = view.field("portal").truthy();
            let over = view.field(if lost { "back" } else { "done" }).truthy();
            g.done = over.then(|| g.done.unwrap_or(now));
            let to = view.field("at").num().unwrap_or(0.).clamp(0., 1.);
            let near = if over { 12. } else { 4. };
            g.at += (to - g.at).max(0.) * (dt * near).min(1.);
        } else if g.way == "leave" {
            // The game was done at once, so the bird still has to get there.
            g.done.get_or_insert(now);
            g.at += (1. - g.at) * (dt * 12.).min(1.);
        }
        let done = g.done.map_or(0., |t| now - t);
        let scale = dpi * self.zoom;
        let pixel = ((size[0] as f32 / 420.).round() as u32).max(2);
        let cells = size.map(|n| n.div_ceil(pixel).max(1));
        let [w, h] = cells.map(f64::from);
        let logical = |n: f64| n * f64::from(scale) / f64::from(pixel);
        let mut one = flight::Way {
            time: now,
            bird: [w * g.at, 0.],
            front: -999.,
            circle: 0.,
            dark: 0.88,
            lit: 1.,
            open: 0.,
            still: calm,
        };
        let mut land = None;
        if lost {
            g.lit += (f64::from(u8::from(g.done.is_some())) - g.lit) * (dt * 2.6).min(1.);
            let flick = if done > 0. && done < 0.5 && !calm && (now * 33.).sin() < 0. {
                0.4
            } else {
                1.
            };
            // Beside the panel, which is on the right.
            let wide = f64::from(size[0] as f32 / scale);
            let panel = (wide * 0.66 - 12.).min(520.) + (wide * 0.07).clamp(12., 110.);
            one.bird = [logical((wide - panel) / 2.).max(29.), h * 0.46];
            one.circle = g.lit * h * 0.75 * flick;
            let shut = ease(now - g.since, 0., 0.35);
            (one.dark, one.lit, one.open) = (0.84 * shut, g.lit, ease(out, 0., 0.5));
        } else if !g.portal {
            let away = ease(done, 0., 0.8);
            let back = g.way == "leave";
            let x = if back { 1. - g.at } else { g.at }.clamp(0.06, 0.94);
            let x = match g.x {
                Some(was) if way.is_empty() => was,
                Some(was) => was + (x - was) * (dt * 5.).min(1.),
                // It flies in from outside.
                None if !calm => f64::from(u8::from(back)) * 1.3 - 0.15,
                None => x,
            };
            g.x = Some(x);
            let band = logical(if size[0] as f32 / scale < 900. {
                88.
            } else {
                108.
            });
            one.bird = [
                w * (x + if back { -0.4 } else { 0.4 } * away),
                h - band - 44. - h * 0.06 - away * h * 0.25,
            ];
            let shut = ease(now - g.since, 0., 0.35);
            one.dark = 0.88 * shut;
            one.circle = h * 0.34;
            one.front = if back {
                w * (1. - g.at) - 40. * ease(g.at, 0.97, 1.)
            } else {
                w * g.at + away * w * 0.4 + if g.at > 0.99 { 40. } else { 0. }
            };
            if back {
                one.circle *= 1. - ease(g.at, 0.8, 1.);
            }
            one.open = ease(out, 0., 0.6);
            if g.way == "make" {
                let hour = 6.6 + g.at * 1.6;
                let mut flight = match self.flight.take() {
                    Some(f) if f.0.size() == cells => f.0,
                    _ => Flight::new(cells),
                };
                land = Some(flight.land(Moment::now().at(hour), 0.7, calm));
                self.flight = Some((flight, now - 60., String::new()));
                one.open = ease(done, 0., 0.75);
            }
            if g.gone.is_some() && !back {
                one.open = 1.;
            }
        }
        let mut name = String::new();
        if !g.portal {
            self.moved += 1;
            name = format!("{LIVE}light {}", self.moved);
            let picture = flight::way(cells, one, land.as_ref());
            self.ui.set_picture(&name, Rc::new(picture));
        }
        let long = |n: u32| Value::from(f64::from((n * pixel) as f32 / scale));
        let all = [
            ("picture", name.as_str().into()),
            ("w", long(cells[0])),
            ("h", long(cells[1])),
            ("at", g.at.into()),
        ];
        self.fact("light", Value::map(all));
        self.glow = Some(g);
    }

    /// Draw what moves behind the main menu, for a window of `size` pixels.
    pub fn scenery(&mut self, now: f64, dpi: f32, size: [u32; 2], calm: bool, status: Status) {
        self.glow(now, dpi, size, calm, status);
        if status != Status::Home {
            return;
        }
        let scale = dpi * self.zoom;
        let pixel = ((size[0] as f32 / 420.).round() as u32).max(2);
        let shown = |name: &str, [w, h]: [u32; 2], pixel: u32| {
            let long = |n: u32| Value::from(f64::from((n * pixel) as f32 / scale));
            Value::map([("picture", name.into()), ("w", long(w)), ("h", long(h))])
        };
        let cells = size.map(|n| n.div_ceil(pixel).max(1));
        let old = self.flight.take().filter(|f| f.0.size() == cells);
        let wait = if calm { 60. } else { 0.05 };
        let due = old
            .as_ref()
            .is_none_or(|(_, drawn, name)| now - drawn >= wait && self.ui.draws(name));
        self.flight = old;
        if due && self.ui.theme().uses("flight") {
            let mut flight = match self.flight.take() {
                Some(f) => f.0,
                None => Flight::new(cells),
            };
            let picture = flight.draw(Moment::now(), [0.5, 0.32], 0.7, calm);
            self.moved += 1;
            let name = format!("{LIVE}flight {}", self.moved);
            self.ui.set_picture(&name, Rc::new(picture));
            self.fact("flight", shown(&name, cells, pixel));
            self.flight = Some((flight, now, name));
        }
        let to = f64::from(u8::from(self.veiled("cloud") || self.veiled("dark")));
        let (was, mut dark, old) = self.mist;
        if to > 0. {
            dark = self.veiled("dark");
        }
        let step = if calm {
            1.
        } else {
            (now - self.now).clamp(0., 0.1) / 0.55
        };
        let closed = was + (to - was).clamp(-step, step);
        // Its cells are twice as large as the flight's.
        let cells = size.map(|n| n.div_ceil(pixel * 2).max(1));
        if closed <= 0. {
            self.fact("mist", Value::Null);
        } else if (closed, dark, cells) != (was, self.mist.1, old) {
            self.moved += 1;
            let name = format!("{LIVE}mist {}", self.moved);
            let picture = Rc::new(flight::mist(cells, closed, dark));
            self.ui.set_picture(&name, picture);
            self.fact("mist", shown(&name, cells, pixel * 2));
        }
        self.mist = (closed, dark, cells);
    }

    /// Bring the menu up to date. `now` is in seconds and `size` in logical pixels.
    pub fn update(&mut self, now: f64, size: [f32; 2], info: &Info, options: &Options) {
        self.feed(now, info, options);
        self.ui.update(now, size.map(|n| n / self.zoom));
        self.hear(info.status, options);
    }
    /// Let the game play a sound for what the player just did in the menu.
    fn hear(&mut self, status: Status, options: &Options) {
        let page = self.ui.state("page").text().to_string();
        let toggled = std::mem::take(&mut self.toggled);
        let sound = self.ui.hear(page, toggled);
        // A backpack has too much in it for that.
        if let Some(sound) = sound
            && status != Status::View
            && options.on("home_sounds")
        {
            self.request("home_sound", vec![sound.into()]);
        }
    }
    /// Take in new values without arranging anything yet.
    pub fn feed(&mut self, now: f64, info: &Info, options: &Options) {
        self.now = now;
        self.zoom = if options.text("menu_size") == "Large" {
            1.15
        } else {
            1.
        };
        if self.until.is_some_and(|t| t < now) {
            self.quiet();
        }
        for (name, picture) in self.pictures.1.try_iter() {
            if let Some(picture) = picture {
                self.ui.set_picture(&name, Rc::new(picture));
            }
        }
        self.ui.calm = options.on("calm");
        // Themes without a quick menu show the pause menu instead.
        let mut info = info.clone();
        if info.status == Status::Quick && !self.quick {
            info.status = Status::Paused;
        }
        let mut now_shown = data(&info, &self.message, options);
        now_shown.extend(self.facts.iter().map(|(k, v)| (k.clone(), v.clone())));
        now_shown.insert("undo".into(), self.undo.as_str().into());
        now_shown.insert("holding".into(), self.holding.as_str().into());
        let query = self.ui.state("query").text();
        let quick = info.status == Status::Quick;
        // The pause menu can have a widget with the player's favorites.
        let widgets = !quick && self.ui.state("page").text().is_empty();
        if quick || widgets || !query.trim().is_empty() {
            let part = |name: &str| now_shown.get(name).cloned().unwrap_or_default();
            let words = self.ui.words.clone();
            let all = Places {
                options: &part("options"),
                shader: &part("shader"),
                worlds: &part("worlds"),
                servers: &part("servers"),
                keys: &part("keys"),
                plugins: &part("plugins"),
                home: part("home").truthy(),
                profiles: part("profiles").truthy(),
                language: words.as_deref(),
            };
            let mut more = Vec::new();
            if !query.trim().is_empty() {
                more.push(("results", find(&query, &all)));
            }
            if quick {
                let recent = self.recent.get_or_insert_with(|| options.recent().into());
                let favorites = options.favorites();
                let recent = recent.iter().filter(|id| !favorites.contains(id));
                let recent: Vec<_> = recent.cloned().collect();
                more.push(("recent", pick(&recent, &all)));
            }
            if quick || widgets {
                more.push(("favorites", pick(options.favorites(), &all)));
            }
            now_shown.extend(more.into_iter().map(|(name, v)| (name.to_string(), v)));
        }
        let device = self.device.as_ref();
        keyboard(&self.ui, &mut now_shown, options, device);
        if !self.line.is_empty() {
            let line = pads::hints(&self.line, options, device, false);
            now_shown.insert("pad_line".into(), line);
        }
        if self.hand.open {
            let rows = self.hand.typer.data(&self.language, options, device);
            now_shown.insert("pad_typing".into(), rows);
        }
        let ids = options.favorites().iter().map(|f| Value::from(f.as_str()));
        now_shown.insert("favorite_ids".into(), ids.collect());
        now_shown.insert("looks".into(), self.looks.into());
        if let Some((above, _)) = &mut self.above {
            let [x, y] = self.pointer.map(|n| Value::from(f64::from(n)));
            let mut shown = now_shown.clone();
            shown.insert("pointer".into(), Value::map([("x", x), ("y", y)]));
            above.set_data(shown);
        }
        self.ui.set_data(now_shown);
    }
    /// Whether the theme has a look for what opens while playing.
    pub fn views(&self) -> bool {
        self.above.is_some()
    }
    /// What the game draws into the menu, in the window's pixels.
    pub fn pictures(&mut self, dpi: f32) -> Vec<Drawn> {
        let mut all = pictures(&self.ui, dpi * self.zoom);
        if let Some((name, run)) = self.ui.run_at_pointer()
            && let Some(Ok(id)) = name.strip_prefix("line ").map(str::parse)
        {
            let what = crate::hud::Picture::Line(id, run as i32);
            let (at, clip) = ([0.; 4], [0.; 4]);
            all.push(Drawn {
                what,
                at,
                clip,
                turn: 0.,
            });
        }
        all
    }
    /// Whether what the game opened last is the chat.
    pub fn talking(&self) -> bool {
        let view = self.facts.get("view").map(|v| v.field("kind").text());
        view.is_some_and(|k| *k == *"chat")
    }
    /// Whether the theme shows the messages while someone types.
    pub fn talks(&self) -> bool {
        self.ui.theme().uses("messages")
    }
    /// Draw what belongs above the game's items.
    pub fn draw_above(
        &mut self,
        dpi: f32,
        size: [u32; 2],
        behind: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) {
        if let Some((ui, renderer)) = &mut self.above {
            let scale = dpi * self.zoom;
            ui.update(self.now, size.map(|n| n as f32 / scale));
            renderer.draw_over(ui, scale, size, Some(behind), output);
        }
    }
    fn quiet(&mut self) {
        self.message.clear();
        self.undo.clear();
        self.until = None;
    }
    /// Whether another frame would look different.
    pub fn moving(&self) -> bool {
        self.ui.moving()
    }
    /// Draw over `behind`, a finished frame that was already submitted.
    pub fn draw(
        &mut self,
        dpi: f32,
        size: [u32; 2],
        behind: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) {
        self.renderer
            .draw_over(&mut self.ui, dpi * self.zoom, size, Some(behind), output);
    }

    pub fn cursor(&self) -> Pointer {
        self.ui.cursor()
    }
    pub fn pointer_moved(&mut self, at: Option<[f32; 2]>) {
        if let Some(at) = at {
            self.pointer = at.map(|n| n / self.zoom);
        }
        self.ui.pointer_moved(at.map(|p| p.map(|n| n / self.zoom)));
    }
    pub fn pointer(&mut self, down: bool) {
        self.down = down;
        if !down {
            self.holding.clear();
        }
        if down {
            self.drew = false;
            self.ui.pointer_down();
        } else {
            self.ui.pointer_up();
        }
    }
    pub fn wheel(&mut self, y: f32) {
        self.ui.wheel(0., y);
    }
    /// A pressed key by its lowercase name, such as "escape" or "arrowup".
    pub fn key(&mut self, name: &str, shift: bool, repeat: bool) {
        // Between the places of the main menu or large screenshots, if the theme wants that.
        let places = || {
            self.facts.get("home").is_some_and(Value::truthy)
                && self.ui.state("page").text().is_empty()
        };
        if matches!(name, "arrowleft" | "arrowright")
            && (!self.ui.state("shot").text().is_empty() || places())
            && !self.ui.typing()
            && !repeat
            && self.ui.shortcut(name)
        {
            return;
        }
        let press = match name {
            "tab" => Press::Tab { back: shift },
            "arrowup" => Press::Up,
            "arrowdown" => Press::Down,
            "pageup" => Press::PageUp,
            "pagedown" => Press::PageDown,
            "arrowleft" => Press::Left { select: shift },
            "arrowright" => Press::Right { select: shift },
            "home" => Press::Home { select: shift },
            "end" => Press::End { select: shift },
            // Holding a key must not press a button over and over.
            "backspace" if self.ui.typing() => Press::Backspace,
            "delete" if self.ui.typing() => Press::Delete,
            "space" if self.ui.typing() => Press::Space,
            _ if repeat => return,
            "enter" => Press::Enter,
            "space" => Press::Space,
            _ => {
                self.ui.shortcut(name);
                return;
            }
        };
        self.ui.press(press);
    }

    /// Open a plugin's own screen. `from` is the page that shows after it, or "key"
    /// to go back to the game.
    pub fn open_app(&mut self, id: &str, from: &str) {
        for (name, to) in [
            ("app", id),
            ("app_from", from),
            ("app_typed", ""),
            ("page", "app"),
        ] {
            self.ui.set_state(name, to.into());
        }
        self.ui.set_state("app_set", false.into());
        self.ui.set_state("app_ask", "".into());
    }
    /// Whether the theme has a frame for plugins' own screens.
    pub fn shows_apps(&self) -> bool {
        self.ui.theme().uses("app_data")
    }
    /// The plugin whose own screen is open, or "".
    pub fn app(&self) -> String {
        match &*self.ui.state("page").text() {
            "app" => self.ui.state("app").text().to_string(),
            _ => String::new(),
        }
    }
    /// The colors that lines of plugins get in the menus. A theme can name its own.
    pub fn paint(&self) -> Paint {
        let named = |name: &str, usual: &str| match self.ui.named(name) {
            Value::Color(c) => Value::Color(c),
            _ => color(usual),
        };
        Paint {
            back: named("base", "#1a222c"),
            good: named("good_ink", "#a9cf86"),
            warn: named("warn_ink", "#ffc46b"),
            bad: named("bad_ink", "#f08a7a"),
            plain: false,
        }
    }
    /// Whether typed letters go into a text field.
    pub fn typing(&self) -> bool {
        self.ui.typing()
    }
    /// The controller types on the keyboard on the screen. Says whether that is open.
    /// `may` is false while the player doesn't use the controller or doesn't want it.
    /// `crossed` says that its cross chose the control, and not the pointer.
    pub fn pad_types(&mut self, may: bool, crossed: bool, held: u32, stick: [f32; 2]) -> bool {
        const WAIT: f64 = 0.4;
        const AGAIN: f64 = 0.09;
        const A: u32 = 1;
        const B: u32 = 2;
        const X: u32 = 4;
        const Y: u32 = 8;
        const START: u32 = 1 << 8;
        const SHIFT: u32 = 1 << 14;
        // The stick counts as the cross.
        let mut held = held;
        for (i, on) in [
            stick[1] > 0.5,
            stick[1] < -0.5,
            stick[0] < -0.5,
            stick[0] > 0.5,
        ]
        .into_iter()
        .enumerate()
        {
            held |= u32::from(on) << (4 + i);
        }
        let fresh = held & !std::mem::replace(&mut self.hand.held, held);
        if !may || !self.typing() {
            self.hand = Hand {
                held,
                // Going over a field with the cross doesn't choose it yet.
                shut: crossed,
                ..Hand::default()
            };
            return false;
        }
        if self.hand.shut {
            // Choosing the field brings it. The pointer may be on something else.
            self.hand.shut = fresh & A == 0;
            self.hand.open = !self.hand.shut && crossed;
            return self.hand.open;
        }
        if !std::mem::replace(&mut self.hand.open, true) {
            return true;
        }
        let mut does = fresh;
        if fresh != 0 {
            self.hand.next = self.now + WAIT;
        } else if held != 0 && self.now >= self.hand.next {
            does = held & (X | 0xf0);
            self.hand.next = self.now + AGAIN;
        }
        let on = |bit: u32| i32::from(does & bit != 0);
        let (right, down) = (on(1 << 7) - on(1 << 6), on(1 << 5) - on(1 << 4));
        if (right, down) != (0, 0) {
            self.hand.typer.go(right, down, &self.language);
        }
        if does & SHIFT != 0 {
            self.hand.typer.shift = !self.hand.typer.shift;
        }
        let typed = if does & A != 0 {
            self.hand.typer.press(&self.language)
        } else if does & X != 0 {
            Typed::Delete
        } else if does & Y != 0 {
            Typed::Text(" ".into())
        } else if does & START != 0 {
            Typed::Send
        } else {
            Typed::Nothing
        };
        match typed {
            Typed::Text(text) => self.insert(&text),
            Typed::Delete => self.key("backspace", false, false),
            Typed::Send => self.key("enter", false, false),
            Typed::Nothing => {}
        }
        if does & B != 0 || does & START != 0 {
            self.hand.shut = true;
            self.hand.open = false;
        }
        true
    }
    /// The keys that the game and plugins have, for a controller's buttons.
    pub fn all_keys(&self) -> Value {
        let part = |name: &str| self.facts.get(name).cloned().unwrap_or_default();
        flat(&part("keys"), &part("plugins"))
    }
    /// Put typed or pasted text into the field in use.
    pub fn insert(&mut self, text: &str) {
        self.ui.insert(text);
    }
    /// A key pressed together with Ctrl. Paste arrives through `insert`.
    pub fn command(&mut self, letter: char) {
        match letter {
            'a' => self.ui.press(Press::SelectAll),
            'c' | 'x' => {
                if let Some(text) = self.ui.selected_text() {
                    self.request("copy", vec![text.into(), "".into()]);
                    if letter == 'x' {
                        self.ui.insert("");
                    }
                }
            }
            'v' if self.ui.typing() => self.request("paste", Vec::new()),
            _ => {
                self.ui.shortcut(&format!("ctrl+{letter}"));
            }
        }
    }
    /// Ask the game for something.
    pub fn request(&mut self, name: &str, args: Vec<serde_json::Value>) {
        let name = name.into();
        self.requests.push(Request { name, args });
    }

    /// Apply changed settings and return what the game has to do.
    pub fn work(&mut self, options: &mut Options) -> Vec<Ask> {
        self.work_with(options, &mut |_, _| false)
    }
    /// `first` sees each action before the menu does. It says whether that was all.
    pub fn work_with(
        &mut self,
        options: &mut Options,
        first: &mut dyn FnMut(&str, &[Value]) -> bool,
    ) -> Vec<Ask> {
        if let Some(problem) = self.ui.take_problem() {
            self.message = problem;
        }
        let mut asks = Vec::new();
        for mut command in self.ui.take_commands() {
            if matches!(&*command.name, "option_draw" | "option_circle") {
                let first = !std::mem::replace(&mut self.drew, true);
                command.args.push(first.into());
            }
            let text = |i: usize| command.args[i].text().to_string();
            self.toggled |= &*command.name == "option_press";
            match &*command.name {
                // The quick menu can't show a theme's own values.
                "option_press" | "option_choose" | "option_slide" | "option_type"
                    if !text(0).starts_with("hud") =>
                {
                    options.used(&text(0));
                }
                "plugin_set" => options.used(&format!("plugin.{}", text(0))),
                _ => {}
            }
            if options.hud_act(&command.name, &command.args) || first(&command.name, &command.args)
            {
                if &*command.name == "option_slide" && self.down {
                    self.holding = text(0);
                }
                continue;
            }
            match &*command.name {
                "resume" => asks.push(Ask::Resume),
                "respawn" => asks.push(Ask::Respawn),
                "quit" => asks.push(Ask::Quit),
                "save" => asks.push(Ask::Save),
                "discard" => asks.push(Ask::Discard),
                "option_press" => options.press(&text(0)),
                "option_choose" => options.choose(&text(0), &text(1)),
                "option_slide" => {
                    options.slide(&text(0), command.args[1].num().unwrap_or(0.));
                    if self.down {
                        self.holding = text(0);
                    }
                }
                "option_type" => options.type_in(&text(0), &text(1)),
                "option_reset" => options.reset_one(&text(0)),
                "favorite" => options.favorite(&text(0)),
                "look_undo" => {
                    options.look_undo();
                    self.message = format!("{} is back to how it was.", options.label());
                    self.until = Some(self.now + MESSAGE_SECONDS);
                }
                "look_save" => options.look_save(false),
                "look_new" => options.look_save(true),
                "look_rename" => options.look_rename(&text(0)),
                "look_delete" => options.look_delete(),
                "message_clear" => self.quiet(),
                "shader_pack" => options.choose_pack(&text(0)),
                "shader_preset" => options.preset(&text(0)),
                "options_reset" => options.reset(),
                "pad_bind" => options.bind(&text(0), &text(1)),
                "pad_own" => options.set_pad_own(command.args[0].truthy()),
                name => {
                    let args = command.args.iter().map(json).collect();
                    self.requests.push(Request {
                        name: name.into(),
                        args,
                    });
                }
            }
        }
        asks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Walk {
        ui: Ui,
        options: Options,
        info: Info,
        now: f64,
        facts: BTreeMap<String, Value>,
        device: Option<Device>,
    }
    impl Walk {
        fn new(dir: &Path) -> Self {
            let (options, _) = Options::open(&dir.join("options.json"), 70.).unwrap();
            let info = Info {
                player: "Guest".into(),
                mode: "Survival".into(),
                seed: Some(12345),
                status: Status::Paused,
                game: "1.8.9",
            };
            let theme = Rc::new(shipped(FILE, CONTRACT).unwrap());
            let first = data(&info, "", &options);
            let mut w = Self {
                ui: Ui::new(theme, SCREEN, first, &Default::default()),
                options,
                info,
                now: 0.,
                facts: BTreeMap::new(),
                device: None,
            };
            w.wait();
            w
        }
        fn wait(&mut self) {
            for _ in 0..5 {
                self.now += 2.;
                let mut shown = data(&self.info, "", &self.options);
                shown.extend(self.facts.clone());
                keyboard(&self.ui, &mut shown, &self.options, self.device.as_ref());
                self.ui.set_data(shown);
                self.ui.update(self.now, [1280., 720.]);
            }
            assert!(!self.ui.moving(), "The menu never settles");
        }
        fn point(&mut self, name: &str, at: f32) {
            let place = |w: &Self| {
                let list = w.ui.controls();
                list.iter().find(|c| c.0 == name).map(|c| c.2)
            };
            // Scroll to what is further down.
            if let Some(a) = place(self).filter(|a| a.y > 640. || a.y < 60.) {
                self.ui.pointer_moved(Some([800., 400.]));
                self.ui.wheel(0., a.y - 360.);
                self.wait();
            }
            let list = self.ui.controls();
            let found = place(self);
            let names: Vec<_> = list.iter().map(|c| &c.0).collect();
            let a = found.unwrap_or_else(|| panic!("No {name:?} in {names:?}"));
            self.ui
                .pointer_moved(Some([a.x + a.w * at, a.y + a.h / 2.]));
        }
        fn click(&mut self, name: &str) -> Vec<String> {
            self.point(name, 0.5);
            self.ui.pointer_down();
            self.ui.pointer_up();
            self.done()
        }
        /// Same routing as Menu::work, without needing a graphics device.
        fn done(&mut self) -> Vec<String> {
            let mut out = Vec::new();
            for c in self.ui.take_commands() {
                if self.options.hud_act(&c.name, &c.args) {
                    continue;
                }
                let text = c.args.first().map(|a| a.text().to_string());
                match (&*c.name, text) {
                    ("option_press", Some(id)) => self.options.press(&id),
                    ("option_slide", Some(id)) => {
                        self.options.slide(&id, c.args[1].num().unwrap());
                    }
                    ("shader_preset", Some(id)) => self.options.preset(&id),
                    ("shader_pack", Some(id)) => self.options.choose_pack(&id),
                    ("option_type", Some(id)) => self.options.type_in(&id, &c.args[1].text()),
                    ("pad_bind", Some(id)) => self.options.bind(&id, &c.args[1].text()),
                    _ => out.push(c.name.to_string()),
                }
            }
            self.wait();
            out
        }
    }

    #[test]
    fn every_menu_setting_can_be_reached_and_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        assert_eq!(w.click("Resume"), ["resume"]);
        assert_eq!(w.click("Save and quit"), ["quit"]);
        w.click("Settings");
        w.point("Field of view", 0.999);
        w.ui.pointer_down();
        w.done();
        assert_eq!(w.options.lens("fov"), 120.);
        // Dragging keeps hold of the slider, even outside of it.
        w.ui.pointer_moved(Some([0., 0.]));
        w.done();
        assert_eq!(w.options.lens("fov"), 30.);
        w.ui.pointer_up();
        w.done();
        w.ui.press(Press::Right { select: false });
        w.done();
        assert_eq!(w.options.lens("fov"), 31.);
        assert!(!w.options.shaders());
        w.click("Shader, Classic");
        w.click("Enhanced, Minecraft with modern light");
        assert!(w.options.shaders());
        w.click("Preset 4");
        assert_eq!(w.options.label(), "Enhanced 4");
        w.click("Camera, open");
        w.click("Light and shadow, closed");
        w.click("Sun and moon shadows, on");
        assert_eq!(w.options.lens("shadows"), 0.);
        w.click("Controls");
        w.click("Invert vertical look, off");
        assert!(w.options.on("invert"));
    }

    #[test]
    fn a_controllers_buttons_are_set_on_its_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.facts.insert("keys".into(), value(&serde_json::json!([{"label": "Inventory", "keys": [
            {"id": "key.hotbar.3", "label": "Hotbar Slot 3", "key": "3", "code": 4, "twin": ""}]}])));
        w.click("Settings");
        w.click("Controls");
        w.click("Controller settings");
        w.device = Some(Device {
            has: 0xffff,
            all: vec![(1, "One".into()), (2, "Two".into())],
            name: "One".into(),
            ..Device::default()
        });
        w.wait();
        w.click("RT, Attack");
        w.click("Hotbar Slot 3");
        assert_eq!(w.options.bound("pad_rt"), "key.hotbar.3");
        w.click("RT, Hotbar Slot 3");
        w.click("Attack");
        assert_eq!(w.options.bound("pad_rt"), "Attack");
        assert!(w.click("Controller, One").is_empty());
        assert_eq!(w.click("Two"), ["pad_use"]);
        w.click("Player list");
        w.click("Hotbar Slot 3");
        assert_eq!(w.options.bound("pad_w4"), "key.hotbar.3");
        assert_eq!(w.click("Settings of its own, off"), ["pad_own"]);
    }

    #[test]
    fn a_plugins_own_screen_has_the_frame_of_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.info.status = Status::Quick;
        let facts = serde_json::json!({
            "favorite_ids": [], "favorites": [], "recent": [],
            "plugins": [{"id": "list", "name": "To do", "author": "oakley", "group": "HUD", "hud": true, "on": true, "opens": true,
                "settings": [], "sees": "", "screen": {"icon": "check", "width": 480, "height": 470, "key": "U"}}],
            "app_data": {"stopped": "", "parts": {
                "top": [{"kind": "field", "items": [{"hint": "What needs doing", "name": "Add"}]}],
                "rest": [{"kind": "checks", "items": [{"id": "3", "name": "Bridge", "on": false}]},
                    {"kind": "buttons", "items": [{"name": "Clear", "main": false, "ask": {"name": "Clear it?", "text": "All of it goes."}}]}]}}
        });
        let put = |w: &mut Walk, facts: &serde_json::Value| {
            let all = facts.as_object().unwrap().iter();
            w.facts = all.map(|(k, v)| (k.clone(), value(v))).collect();
            w.wait();
        };
        put(&mut w, &facts);
        w.click("Open To do");
        assert_eq!(w.click("Bridge, To do, not done"), ["app_press"]);
        assert_eq!(w.click("Delete Bridge"), ["app_press"]);
        // A careful button asks first.
        assert!(w.click("Clear").is_empty());
        let list = w.ui.controls();
        let sure = list.iter().rfind(|c| c.0 == "Clear").unwrap().2;
        w.ui.pointer_moved(Some([sure.x + 5., sure.y + 5.]));
        w.ui.pointer_down();
        w.ui.pointer_up();
        assert_eq!(w.done(), ["app_press"]);
        w.click("Settings of To do");
        w.ui.shortcut("escape");
        w.done();
        assert_eq!(&*w.ui.state("page").text(), "app");
        let mut gone = facts.clone();
        gone["app_data"]["stopped"] = "It took too long to answer.".into();
        put(&mut w, &gone);
        assert_eq!(w.click("Start it again"), ["app_again"]);
        w.ui.shortcut("escape");
        w.done();
        assert_eq!(&*w.ui.state("page").text(), "");
    }

    #[test]
    fn the_quick_menu_changes_things_beside_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let fps = Value::map([
            ("id", "fps".into()),
            ("name", "Frame rate".into()),
            ("on", false.into()),
            ("settings", Value::Null),
        ]);
        w.info.status = Status::Quick;
        let show = |w: &mut Walk| {
            let shown = data(&w.info, "", &w.options);
            let plugins: Value = [fps.clone()].into_iter().collect();
            let all = Places {
                options: &shown["options"],
                shader: &shown["shader"],
                worlds: &Value::Null,
                servers: &Value::Null,
                keys: &Value::Null,
                plugins: &plugins,
                home: false,
                profiles: false,
                language: None,
            };
            let ids = w
                .options
                .favorites()
                .iter()
                .map(|f| Value::from(f.as_str()));
            w.facts = [
                ("favorites".to_string(), pick(w.options.favorites(), &all)),
                ("favorite_ids".into(), ids.collect()),
                ("plugins".into(), plugins.clone()),
            ]
            .into();
            w.wait();
        };
        show(&mut w);
        assert!(w.ui.typing(), "The search is ready to type in");
        w.point("Field of view", 0.999);
        w.ui.pointer_down();
        w.done();
        w.ui.pointer_up();
        w.done();
        assert_eq!(w.options.lens("fov"), 120.);
        w.options.favorite("plugin.fps");
        show(&mut w);
        assert_eq!(w.click("Frame rate, off"), ["plugin_set"]);
        assert_eq!(w.click("Remove Frame rate from favorites"), ["favorite"]);
        assert_eq!(w.click("Edit HUD"), ["hud_arrange"]);
        w.click("All settings and plugins");
        w.click("Close");
        w.ui.shortcut("quick");
        assert_eq!(w.done(), ["resume"]);
        w.ui.shortcut("escape");
        assert_eq!(w.done(), ["resume"]);
        // Its key does nothing in the other menus.
        w.info.status = Status::Paused;
        w.wait();
        w.ui.shortcut("quick");
        assert!(w.done().is_empty());
    }

    #[test]
    fn progress_shows_a_tree_and_everything_the_game_counts() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let deed = |id: &str,
                    name: &str,
                    row: i32,
                    done: bool,
                    open: bool,
                    after: &str,
                    before: &str| {
            serde_json::json!({"id": id, "name": name, "text": "", "done": done, "open": open, "hard": false, "column": 1,
                "row": row, "after": after, "after_name": before, "after_column": 0, "after_row": 0, "item": 1, "data": 0})
        };
        let thing = |name: &str, kind: &str, mined: i32| {
            serde_json::json!({"name": name, "kind": kind, "item": 1, "data": 0, "mined": mined, "crafted": 0, "used": 0,
                "broken": 0, "total": mined, "how": "Mined", "say": {"mined": mined.to_string(), "total": mined.to_string()}})
        };
        let gone = serde_json::json!({"have": 1, "all": 3, "left_title": "Not yet", "left": "Ghast, Witch", "more": 0});
        let facts = serde_json::json!({
            "here": {"name": "Valley", "mode": "Survival", "server": false, "hard": false, "port": ""},
            "plugins": [{"id": "statistics", "name": "Statistics", "note": "", "on": false, "settings": [
                {"id": "plugin.statistics.played", "on": true}, {"id": "plugin.statistics.deaths", "on": false}]}],
            "progress": {"done": 1, "total": 2,
                "achievements": [deed("a", "Taking Inventory", 0, true, true, "", ""),
                    deed("ab", "Getting Wood", 1, false, true, "a", "Taking Inventory")],
                "main": [{"id": "played", "name": "Played", "value": "2.00 h"}, {"id": "deaths", "name": "Deaths", "value": "3"}],
                "went": [{"name": "Distance Walked", "value": "1.00 km", "count": 100000}],
                "rest": [{"name": "Cake Slices Eaten", "value": "5", "count": 5}], "food": gone.clone(), "hunted": gone,
                "items": [thing("Dirt", "Blocks", 5), thing("Cobblestone", "Blocks", 40), thing("Apple", "Food", 1)],
                "mobs": [{"id": 54, "name": "Zombie", "killed": 7, "by": 1, "say": "7"}]},
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.info.status = Status::Paused;
        w.ui.set_state("page", "progress".into());
        w.wait();
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        // What can be done next shows first.
        assert!(sees(&w, "Comes after") && !sees(&w, "Leads to"));
        w.click("Taking Inventory, Done");
        w.wait();
        assert!(sees(&w, "Leads to") && !sees(&w, "Comes after"));
        w.click("Statistics");
        w.wait();
        assert!(sees(&w, "Cake Slices Eaten") && sees(&w, "Not yet: Ghast, Witch"));
        assert_eq!(w.click("Deaths, keep on the HUD"), ["plugin_set"]);
        w.click("Items");
        w.wait();
        let shown = w.ui.shown_text();
        let place = |what: &str| shown.iter().position(|t| t == what).unwrap();
        assert!(place("Cobblestone") < place("Dirt") && place("Dirt") < place("Apple"));
        w.click("Mobs");
        w.wait();
        assert!(sees(&w, "Killed you 1"));
    }

    #[test]
    fn the_death_screen_keeps_the_place_in_the_notes() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let facts = serde_json::json!({
            "here": {"name": "Valley", "mode": "Survival", "server": false, "hard": false, "port": "", "death":
                {"cause": "You fell from a high place", "score": 137, "at": "-112, 64, 238", "things": "there"}},
            "notes": {"here": "world:Valley", "places": []},
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.info.status = Status::Dead;
        w.wait();
        let text = w.ui.shown_text().join("\n");
        for part in [
            "You fell from a high place",
            "Score 137",
            "Your things are at -112, 64, 238.",
        ] {
            assert!(text.contains(part), "{text}");
        }
        assert_eq!(w.click("Keep the place in notes"), ["note_mark"]);
        w.wait();
        let left = w.ui.controls();
        assert!(!left.iter().any(|c| c.0 == "Keep the place in notes"));
        assert!(w.ui.named("hud_hidden").truthy());
        assert_eq!(w.click("Respawn"), ["respawn"]);
    }

    #[test]
    fn escape_steps_back_and_then_returns_to_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.click("Settings");
        assert!(w.ui.shortcut("escape"));
        assert!(w.done().is_empty());
        w.ui.shortcut("escape");
        assert_eq!(w.done(), ["resume"]);
        // Nobody can walk away from a failed save or a death by accident.
        for (status, button, ask) in [
            (Status::Dead, "Respawn", "respawn"),
            (Status::SaveFailed, "Try again", "save"),
        ] {
            w.info.status = status;
            w.wait();
            w.ui.shortcut("escape");
            assert!(w.done().is_empty());
            assert_eq!(w.click(button), [ask]);
        }
    }

    #[test]
    fn worlds_servers_and_keys_reach_the_game() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let facts = serde_json::json!({
            "home": true, "worlds": [
                {"id": "a", "name": "First light", "seed": "5", "mode": "Survival", "level": "Easy", "kind": "flat", "code": "3;minecraft:sand;2;", "picture": ""},
                {"id": "b", "name": "Skyreach", "picture": ""}],
            "servers": [{"id": 0, "name": "Summit", "address": "summit.example", "state": "on", "now": "4 of 20", "ping": 30, "note": ""}],
            "keys": [{"label": "Moving", "keys": [{"id": "key.jump", "label": "Jump", "key": "Space", "code": 57, "twin": ""}]}],
            "packs": [{"id": "x", "name": "Warm Woods", "note": "", "on": false}],
            "stage": {"on": true, "id": "world:a", "state": "", "veil": "", "light_top": true, "light_low": false},
            "places": [
                {"id": "world:a", "name": "First light", "note": "Survival", "when": "You left just now", "picture": ""},
                {"id": "server:summit.example", "name": "Summit", "note": "summit.example", "when": "You left today", "picture": ""}],
            "accounts": {"waiting": false, "busy": false, "told": "", "always": "Robin_1", "list": [
                {"id": "1", "name": "Robin_1", "here": true, "face": ""}, {"id": "2", "name": "WrenFilms", "here": false, "face": ""}]},
            "skins": {"face": "", "told": "", "busy": false, "worn": 0, "tried": 1, "all": [
                {"name": "Yours", "picture": ""}, {"name": "Notch", "picture": ""}]},
        });
        w.info.status = Status::Home;
        w.facts = facts
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), value(v)))
            .collect();
        w.wait();
        assert_eq!(w.click("Continue First light"), ["home_play"]);
        assert_eq!(w.click("Fly to Summit"), ["home_go"]);
        w.ui.shortcut("arrowright");
        assert_eq!(w.done(), ["home_step"]);
        assert_eq!(w.ui.named("home_view").text().as_ref(), "home");
        assert_eq!(
            w.click("Account and skin, Guest"),
            ["skin_page", "account_page"]
        );
        assert_eq!(w.ui.named("home_view").text().as_ref(), "you");
        w.ui.set_state("page", "options".into());
        w.wait();
        let view = w.ui.named("home_view").text().to_string();
        let room = view.strip_prefix("beside ").and_then(|n| n.parse().ok());
        assert!(room.is_some_and(|n: u32| n < 500), "{view}");
        w.ui.set_state("page", "skin".into());
        w.wait();
        w.ui.insert("Notch");
        w.ui.press(Press::Enter);
        assert_eq!(w.done(), ["skin_find"]);
        assert_eq!(w.click("Try on Yours"), ["skin_try"]);
        assert_eq!(w.click("Wear it"), ["skin_wear"]);
        assert_eq!(w.click("Go back"), ["skin_undo"]);
        // Accounts are on the other side. The one that plays does nothing.
        assert!(w.click("Robin_1, playing now").is_empty());
        assert_eq!(
            w.click("WrenFilms, switch to this account"),
            ["skin_undo", "account_use"]
        );
        assert_eq!(w.click("Add an account"), ["account_add"]);
        w.click("Back");
        w.click("Multiplayer");
        // The player stays beside this page too.
        let view = w.ui.named("home_view").text().to_string();
        assert!(view.starts_with("beside "), "{view}");
        assert_eq!(w.click("Join Summit"), ["server_join"]);
        // The chosen one opens beside the others, and Escape closes that first.
        w.click("Edit Summit");
        w.ui.set_state("server_address", "summit example".into());
        w.wait();
        assert!(w.ui.shown_text().iter().any(|t| t.contains("no spaces")));
        w.ui.set_state("server_address", "summit.example".into());
        w.wait();
        assert_eq!(
            w.ui.state("server_address").text().as_ref(),
            "summit.example"
        );
        assert_eq!(w.click("Save"), ["server_edit", "server_packs"]);
        assert_eq!(w.click("Remove Summit"), ["server_remove"]);
        // An address that isn't in the list can be joined, or written down.
        w.ui.set_state("seeking", "play.example.net".into());
        w.wait();
        assert_eq!(w.click("Join play.example.net"), ["server_join"]);
        w.click("Add to your servers");
        assert_eq!(
            w.click("Add"),
            ["server_add", "server_edit", "server_packs", "servers_check"]
        );
        w.ui.shortcut("escape");
        w.wait();
        w.click("Singleplayer");
        w.ui.set_state("seeking", "SKY".into());
        w.wait();
        assert!(!w.ui.controls().iter().any(|c| c.0 == "First light"));
        w.ui.set_state("seeking", "".into());
        w.wait();
        assert_eq!(w.click("Play First light"), ["world_play"]);
        w.click("Skyreach");
        w.click("Delete Skyreach");
        w.click("Cancel");
        w.click("Delete Skyreach");
        assert_eq!(w.click("Delete"), ["world_delete"]);
        w.click("First light");
        w.click("Recreate");
        assert_eq!(w.ui.state("c_code").text().as_ref(), "3;minecraft:sand;2;");
        w.ui.shortcut("escape");
        w.wait();
        // An unfinished world waits in the list until it is made.
        w.click("Go on with First light 2");
        assert_eq!(w.click("Create world"), ["world_create"]);
        w.ui.set_state("page", "look".into());
        w.wait();
        w.click("Controls");
        assert_eq!(w.click("Jump, Space"), ["key_listen"]);
        w.click("Space, Jump");
        assert_eq!(w.click("Take Jump off this key"), ["key_put"]);
        w.click("F, nothing");
        w.click("Add something to this key");
        assert_eq!(w.click("Put Jump on this key"), ["key_put"]);
        w.click("Resource packs");
        assert_eq!(w.click("Use Warm Woods"), ["pack_use"]);
        w.click("Close");
        w.click("Quit");
        w.click("Cancel");
        w.click("Quit");
        w.ui.press(Press::Enter);
        assert_eq!(w.done(), ["exit"]);
    }

    #[test]
    fn profiles_switch_and_back_up_from_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        // Games without the launcher have none.
        let names = |w: &Walk| -> Vec<String> {
            let list = w.ui.controls();
            list.into_iter().map(|c| c.0).collect()
        };
        assert!(!names(&w).iter().any(|n| n.starts_with("Profile")));
        let facts = serde_json::json!({
            "profiles": [
                {"id": 1, "index": 0, "name": "Default", "here": true, "look": "Enhanced 2", "plugins": 4, "account": ""},
                {"id": 2, "index": 1, "name": "Bed Wars", "here": false, "look": "Competitive", "plugins": 1, "account": "Robin_1"}],
            "profile": {"id": 1, "name": "Default"}, "safe": true,
            "backups": [
                {"id": "a", "profile": 1, "name": "Default", "gone": false, "why": "Before a change", "age": "Backed up 2 hours ago"},
                {"id": "b", "profile": 9, "name": "Old", "gone": true, "why": "Before it was deleted", "age": "Backed up 3 days ago"}],
            "themes": [
                {"id": "kestrel", "name": "Sparrow", "note": "Comes with Sparrow", "here": true},
                {"id": "my/mine", "name": "mine", "note": "Changes the HUD", "here": false}],
            "layout": {"hud": false, "menu": false},
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.wait();
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        assert!(sees(&w, "Plugins are off for this game"));
        w.click("Profile, Default");
        assert!(names(&w).contains(&"Use Bed Wars".to_string()));
        w.click("All profiles");
        assert!(sees(&w, "Enhanced 2, 4 plugins on"));
        assert!(sees(&w, "Competitive, 1 plugin on, plays as Robin_1"));
        assert!(!names(&w).contains(&"Use Default".to_string()));
        assert!(!names(&w).contains(&"Delete Default".to_string()));
        assert_eq!(w.click("Use Bed Wars"), ["profile_use"]);
        w.click("More for Default, closed");
        assert_eq!(w.click("Back up Default"), ["profile_backup"]);
        w.click("More for Bed Wars, closed");
        assert!(!names(&w).contains(&"Back up Default".to_string()));
        w.click("Rename Bed Wars");
        assert_eq!(w.ui.state("who_name").text().as_ref(), "Bed Wars");
        assert_eq!(w.click("Save the name"), ["profile_rename"]);
        w.click("More for Default, closed");
        assert!(!names(&w).contains(&"Delete Default".to_string()));
        w.click("Duplicate Default");
        assert_eq!(w.click("Save the name"), ["profile_duplicate"]);
        w.click("More for Bed Wars, closed");
        w.click("Delete Bed Wars");
        assert_eq!(w.click("Yes, delete Bed Wars"), ["profile_remove"]);
        // Backups can be used here too, after a question.
        w.click("Backups, closed");
        assert!(w.click("Restore Default, Backed up 2 hours ago").is_empty());
        assert_eq!(w.click("Yes, restore Default"), ["profile_restore"]);
        w.click("Bring back Old, Backed up 3 days ago");
        assert_eq!(w.click("Yes, restore Old"), ["profile_restore"]);
        w.click("Every plugin");
        assert!(sees(&w, "Plugins are off for this game"));
        w.click("Menus");
        w.point("Edit the menus", 0.5);
        w.ui.pointer_moved(Some([700., 400.]));
        w.ui.wheel(0., 400.);
        w.wait();
        assert_eq!(w.click("Use the mine theme"), ["profile_theme"]);
    }

    #[test]
    fn familiar_menus_keep_every_page_and_lead_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let facts = serde_json::json!({
            "keys": [{"label": "Movement", "keys": []}],
            "profiles": [{"id": 1, "index": 0, "name": "Default", "here": true, "look": "Enhanced 2", "plugins": 4, "account": ""}],
            "profile": {"id": 1, "name": "Default"},
            "plugins": [{"id": "fps", "name": "FPS", "note": "", "on": true, "settings": []}],
            "layout": {"hud": false, "menu": false}, "speed": {"any": false},
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.options.knows("mc_menus");
        w.wait();
        w.click("Settings");
        w.click("Menus");
        w.click("Familiar");
        assert!(w.options.on("mc_menus"));
        w.click("Done");
        // The same pages as before, one step below Options.
        let pages = [
            "Graphics",
            "Video settings",
            "World",
            "Music and sounds",
            "Controls",
            "Chat settings",
            "Skin",
            "Resource packs",
            "Plugins",
            "Profiles",
            "HUD and theme",
            "Language and menus",
            "Accessibility",
        ];
        for page in pages {
            w.click(page);
            assert_ne!(w.ui.state("page").text().as_ref(), "options", "{page}");
            w.click("Done");
            assert_eq!(w.ui.state("page").text().as_ref(), "options", "{page}");
        }
        w.click("Search everything");
        w.ui.insert("reduce motion");
        w.wait();
        let shown = w.ui.shown_text();
        assert!(
            shown.iter().any(|t| t.contains("reduce motion")),
            "{shown:?}"
        );
        w.click("Done");
        w.click("Use Sparrow's menus instead");
        assert!(!w.options.on("mc_menus"));
        assert_eq!(w.ui.state("page").text().as_ref(), "look");
    }

    #[test]
    fn notes_stats_and_screenshots_have_pages() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let span = |hits: u32| {
            serde_json::json!({
                "any": hits > 0, "hits": hits, "kills": 5, "swings": "52%", "reach": "2.94", "combo": 7, "record": "3 and 1",
                "servers": [{"name": "Summit", "matches": 4, "won": 3, "hits": hits}],
            })
        };
        let facts = serde_json::json!({
            "notes": {"here": "world:Valley", "places": [
                {"id": "world:Valley", "name": "Valley", "text": "Old", "marks": [{"index": 0, "name": "Home", "at": "1, 64, 2"}]},
                {"id": "server:summit.example", "name": "Summit", "text": "Ask Robin", "marks": []}]},
            "stats": {"any": true, "row": 2, "best": 6, "matches": [{"game": "Skywars", "day": "won today", "kills": 3, "hits": 14, "time": "6:12"}], "today": span(0), "week": span(40), "all": span(900)},
            "shots": {"list": [
                {"id": "a.png", "name": "Valley", "day": "Today, 14:02", "picture": ""},
                {"id": "b.png", "name": "Summit", "day": "Today, 13:10", "picture": ""}], "more": 3},
            "shot_large": "",
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.wait();
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        w.click("Settings");
        w.click("Journal");
        w.click("Notes");
        assert!(sees(&w, "1, 64, 2"));
        assert_eq!(w.ui.state("note_text").text().as_ref(), "Old");
        w.click("Note for Valley");
        w.ui.insert(" oak");
        assert_eq!(w.done(), ["note_write"]);
        // A long note scrolls inside its field to where the player writes.
        let top = |w: &Walk| {
            let list = w.ui.controls();
            let field = list.iter().find(|c| c.0 == "Note for Valley").unwrap();
            field.2.y
        };
        let before = top(&w);
        w.ui.insert(&" where the boats are".repeat(150));
        w.done();
        assert!(top(&w) < before - 100.);
        for _ in 0..60 {
            w.ui.press(Press::Up);
            w.wait();
        }
        assert!((top(&w) - before).abs() < 1.);
        assert_eq!(w.click("Copy where Home is"), ["copy"]);
        assert_eq!(w.click("Remove Home"), ["note_unmark"]);
        w.click("Name of the place");
        w.ui.insert("Mine");
        w.ui.press(Press::Enter);
        assert_eq!(w.done(), ["note_mark"]);
        w.click("Notes for Summit");
        assert_eq!(w.ui.state("note_text").text().as_ref(), "Ask Robin");
        assert!(!sees(&w, "Mark where I stand"));
        w.click("PvP stats");
        w.click("Today");
        assert!(sees(&w, "Nothing counted yet"));
        w.click("All");
        assert!(sees(&w, "900") && sees(&w, "Summit"));
        assert!(sees(&w, "2 wins in a row, best 6") && sees(&w, "Skywars, won today"));
        w.click("Delete all PvP stats");
        assert_eq!(w.click("Delete"), ["stats_clear"]);
        w.click("Screenshots");
        assert_eq!(w.click("Show more"), ["shots_more"]);
        assert_eq!(w.click("Valley, Today, 14:02"), ["shot_show"]);
        // From one to the next without closing it.
        let has = |w: &Walk, name: &str| w.ui.controls().iter().any(|c| c.0 == name);
        assert!(!has(&w, "Newer screenshot"));
        assert_eq!(w.click("Older screenshot"), ["shot_show"]);
        assert_eq!(w.ui.state("shot").text().as_ref(), "b.png");
        assert!(!has(&w, "Older screenshot") && has(&w, "Newer screenshot"));
        // The arrow keys do the same, and stop at the ends.
        let key = |w: &mut Walk, name: &str| {
            w.ui.shortcut(name);
            w.done()
        };
        assert_eq!(key(&mut w, "arrowleft"), ["shot_show"]);
        assert_eq!(w.ui.state("shot").text().as_ref(), "a.png");
        assert!(key(&mut w, "arrowleft").is_empty());
        key(&mut w, "arrowright");
        w.click("Fill the screen");
        assert!(has(&w, "Smaller") && !has(&w, "Copy"));
        key(&mut w, "escape");
        assert_eq!(w.ui.state("shot").text().as_ref(), "b.png");
        assert_eq!(w.click("Show in folder"), ["shot_folder"]);
        assert_eq!(w.click("Copy"), ["shot_copy"]);
        assert_eq!(w.click("Delete"), ["shot_delete"]);
        assert_eq!(w.ui.state("shot").text().as_ref(), "");
    }

    #[test]
    fn replays_are_watched_with_a_bar_instead_of_the_pause_menu() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let mut facts = serde_json::json!({
            "home": true, "shots": {"list": [], "more": 0},
            "replays": [{"id": "a.replay", "name": "Valley", "day": "Today, 14:02", "note": "2 minutes, 4.0 MB", "death": true, "clip": false}],
            "replay": {"on": true, "clip": false, "moments": [{"id": 0, "kind": "death", "name": "Death at 0:42", "at": 0.35}], "name": "Valley", "at": 0.5, "time": "1:00", "whole": "2:00", "paused": false,
                "busy": false, "speed": 1, "follow": "Robin_1", "players": ["Robin_1", "WrenFilms"],
                "views": 2, "along": false, "filming": false, "filmed": 0},
        });
        let mut tell = |w: &mut Walk, home: bool| {
            facts["home"] = home.into();
            let facts = facts.as_object().unwrap().iter();
            w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
            w.wait();
        };
        tell(&mut w, false);
        assert_eq!(w.click("Pause"), ["replay_pause"]);
        assert_eq!(w.click("10 seconds back"), ["replay_skip"]);
        w.click("Follow, With Robin_1");
        assert_eq!(w.click("WrenFilms"), ["replay_follow"]);
        w.click("Speed, Normal speed");
        assert_eq!(w.click("Twice"), ["replay_speed"]);
        w.click("Moments, Moments");
        assert_eq!(w.click("Death at 0:42"), ["replay_to"]);
        assert_eq!(w.click("Add this view"), ["replay_view"]);
        w.click("Follow, With Robin_1");
        assert_eq!(w.click("The camera path"), ["replay_along"]);
        assert_eq!(w.click("Save a video from here"), ["replay_film"]);
        w.click("Settings");
        w.click("Journal");
        w.click("Replays");
        let has = |w: &Walk, name: &str| w.ui.controls().iter().any(|c| c.0 == name);
        assert!(!has(&w, "Watch Valley, Today, 14:02"));
        tell(&mut w, true);
        assert_eq!(
            w.click("Last death in Valley, Today, 14:02"),
            ["replay_moment"]
        );
        assert!(!has(&w, "Last clip in Valley, Today, 14:02"));
        w.click("Settings");
        w.click("Journal");
        w.click("Replays");
        w.click("Delete Valley, Today, 14:02");
        assert_eq!(w.click("Delete Valley"), ["replay_delete"]);
        assert_eq!(w.click("Watch Valley, Today, 14:02"), ["replay_watch"]);
        assert_eq!(w.ui.state("page").text().as_ref(), "");
    }

    #[test]
    fn the_pause_menu_has_widgets_to_use_and_arrange() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let one = |id: &str, name: &str, wide: u32, high: u32, sizes: u32| {
            let size = ["small", "wide", "large"][(wide + high - 2) as usize];
            serde_json::json!({"id": id, "name": name, "size": size,
                "sizes": sizes, "wide": wide, "high": high, "plugin": id == "counter", "rows": [
                {"kind": "text", "label": "", "value": "4"}, {"kind": "button", "name": "Add"}]})
        };
        let facts = serde_json::json!({
            "widgets": {
                "list": [one("media", "Media player", 2, 2, 2), one("clock", "Clock", 1, 1, 2), one("counter", "Counter", 1, 1, 1),
                    one("timer", "Timer", 1, 1, 1), one("notes", "Notes for this world", 2, 1, 3), one("shots", "Latest screenshots", 2, 1, 2)],
                "more": [{"id": "place", "name": "Where you are"}], "plugins": [{"id": "tasks", "name": "Tasks"}],
                "example": [{"text": "out.button(\"Add\");", "deep": 8}], "code": "code",
            },
            "session": {"date": "Wednesday, December 23", "time": "9:38 PM", "played": "12 min", "timer": "4:59", "timing": true},
            "media": {"apps": [{"id": "a", "name": "Music app", "on": true}, {"id": "b", "name": "Browser", "on": false}],
                "title": "Pale lanterns", "artist": "Northfold", "picture": "", "playing": true, "at": 0.3, "now": "1:11", "whole": "3:34",
                "volume": 0.6, "can_play": true, "can_next": true, "can_previous": false, "can_seek": true, "can_shuffle": true},
            "notes": {"here": "world:Valley", "places": [{"id": "world:Valley", "name": "Valley", "text": "Old", "marks": []}]},
            "shots": {"list": [{"id": "a.png", "name": "Valley", "day": "Today, 14:02", "picture": ""}], "more": 0},
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.wait();
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        assert!(sees(&w, "9:38 PM") && sees(&w, "Pale lanterns") && sees(&w, "3:34"));
        for name in [
            "Pause the music",
            "Next",
            "Shuffle, off",
            "Show Browser",
            "Volume",
            "Place in Pale lanterns",
        ] {
            assert_eq!(w.click(name), ["media_do"], "{name}");
        }
        assert_eq!(w.click("Add, Counter"), ["widget_press"]);
        assert_eq!(w.click("Stop, timer"), ["timer_add"]);
        assert_eq!(w.click("Screenshot, Valley, Today, 14:02"), ["shot_show"]);
        w.ui.shortcut("escape");
        w.wait();
        w.click("Write a note for Valley");
        w.ui.insert(" oak");
        assert_eq!(w.done(), ["note_write"]);
        assert_eq!(w.ui.state("note_text").text().as_ref(), "Old oak");
        w.click("Edit widgets");
        assert!(!w.ui.state("writing").truthy());
        // What a widget does rests while it can be moved.
        w.point("Move Counter", 0.5);
        w.ui.pointer_down();
        w.point("Move Media player", 0.5);
        w.ui.pointer_up();
        assert_eq!(w.done(), ["widget_move"]);
        assert_eq!(w.click("Size of Clock, small"), ["widget_size"]);
        assert_eq!(w.click("Remove Counter"), ["widget_remove"]);
        assert_eq!(w.click("Add Where you are"), ["widget_add"]);
        assert_eq!(w.click("Add Tasks"), ["widget_add"]);
        w.click("Make your own");
        assert!(sees(&w, "out.button"));
        assert_eq!(w.click("Copy example"), ["copy"]);
        for _ in 0..2 {
            w.ui.shortcut("escape");
            assert!(w.done().is_empty());
        }
        w.ui.shortcut("escape");
        assert_eq!(w.done(), ["resume"]);
        // The main menu has them too, beside its own buttons.
        w.info.status = Status::Home;
        w.wait();
        assert!(sees(&w, "9:38 PM") && sees(&w, "Sparrow"));
        assert_eq!(w.click("Next"), ["media_do"]);
        w.click("Edit widgets");
        assert!(!sees(&w, "Sparrow") && !sees(&w, "Make your own"));
        assert_eq!(w.click("Remove Clock"), ["widget_remove"]);
        w.click("Done");
        w.click("Singleplayer");
        assert!(!sees(&w, "9:38 PM"));
    }

    #[test]
    fn the_speed_page_says_what_holds_the_game_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let show = |w: &mut Walk, speed: serde_json::Value, same: bool| {
            let facts = serde_json::json!({
                "speed": speed,
                "advice": {"name": "Test card, 2560 x 1440 at 240 Hz", "note": "16 GB", "same": same, "saved": true,
                    "rows": [{"name": "Render distance", "note": "Now 32 chunks", "value": "16 chunks", "new": !same}]},
            });
            let facts = facts.as_object().unwrap().iter();
            w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
            w.wait();
        };
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        let nothing = serde_json::json!({"ready": false, "recording": false, "kept": false});
        show(&mut w, nothing, true);
        w.click("Settings");
        w.click("Speed");
        assert!(sees(&w, "Nothing measured yet") && sees(&w, "already match"));
        w.click("Look at them");
        assert!(sees(&w, "Nothing would change") && !sees(&w, "Use these"));
        w.click("Close");
        let all = serde_json::json!({
            "ready": true, "recording": false, "kept": true, "fps": "248 FPS", "low": "171 FPS", "lowest": "",
            "bars": [{"high": 0.4, "slow": false}, {"high": 1, "slow": true}],
            "title": "Your graphics card is the limit", "note": "Shadows take the most time.", "lower": "Lower shadows",
            "rows": [{"name": "Terrain", "processor": "0.40 ms", "card": "1.10 ms"}],
            "counts": "412 draws.", "knows_card": true,
        });
        show(&mut w, all, false);
        assert!(sees(&w, "Slowest 1%, 171 FPS") && !sees(&w, "Slowest 0.1%"));
        assert_eq!(w.click("Lower shadows"), ["speed_lower"]);
        w.click("Detailed");
        assert!(sees(&w, "1.10 ms") && sees(&w, "412 draws") && !sees(&w, "Lower shadows"));
        w.click("Look at them");
        assert_eq!(w.click("Use these"), ["speed_use"]);
        assert!(!sees(&w, "Recommended settings"));
        assert!(!sees(&w, "Aim for"));
        w.click("Adaptive quality, off");
        assert!(sees(&w, "Aim for") && sees(&w, "Resolution too"));
        w.point("Look at them", 0.5);
        w.ui.wheel(0., 2000.);
        w.wait();
        w.click("Skip terrain you can't see, on");
        assert!(!w.options.on("skip_hidden"));
        assert_eq!(w.click("Record 60 seconds"), ["speed_record"]);
        assert_eq!(w.click("Save the last recording"), ["speed_save"]);
    }

    #[test]
    fn a_chest_can_be_sorted_only_where_the_game_allows_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.info.status = Status::View;
        let slots = |from: i32, to: i32| -> Vec<_> {
            let one = |id| serde_json::json!({"id": id, "full": false});
            (from..to).map(one).collect()
        };
        for own in [true, false] {
            let view = serde_json::json!({
                "kind": "chest", "title": "Chest", "sorts": own,
                "slots": slots(0, 27), "bag": slots(27, 54), "hot": slots(54, 63),
            });
            w.facts = [("view".to_string(), value(&view))].into();
            w.wait();
            let all = w.ui.seen();
            assert_eq!(all.iter().filter(|p| p.0.starts_with("slot ")).count(), 63);
            let there = |name: &str| w.ui.controls().iter().any(|c| c.0 == name);
            assert_eq!([there("Sort"), there("Take all")], [own; 2]);
        }
    }

    #[test]
    fn a_quick_way_shows_no_words() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.info.status = Status::View;
        for quiet in [true, false] {
            let view = serde_json::json!({"kind": "wait", "way": "open", "quiet": quiet, "title": "Summit",
                "note": "", "at": 0.5, "late": false, "cancel": true, "done": false});
            w.facts = [("view".to_string(), value(&view))].into();
            w.wait();
            assert_eq!(w.ui.controls().iter().any(|c| c.0 == "Cancel"), !quiet);
        }
    }

    #[test]
    fn a_lost_connection_offers_what_helps() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.info.status = Status::View;
        let show = |w: &mut Walk, view: serde_json::Value| {
            w.facts = [("view".to_string(), value(&view))].into();
            w.wait();
        };
        let has = |w: &Walk, what: &str| w.ui.controls().iter().any(|c| c.0 == what);
        let lost = |why: &str, backup: &str| {
            serde_json::json!({
                "kind": "lost", "why": why, "title": "Summit", "text": "", "server": "Summit", "back": false, "live": "",
                "lines": [], "facts": [{"name": "Address", "value": "sumit.example"}], "copy": "", "backup": backup, "world": "",
                "mean": {"name": "Summit", "address": "summit.example"},
            })
        };
        show(
            &mut w,
            serde_json::json!({"kind": "wait", "way": "join", "title": "Summit", "note": "Connecting", "at": 0.1,
                "part": 0, "late": false, "cancel": true, "done": false}),
        );
        assert_eq!(w.click("Cancel"), ["view_press"]);
        show(&mut w, lost("silent", ""));
        assert_eq!(w.click("Join again"), ["view_press"]);
        assert!(!has(&w, "Use this"));
        show(&mut w, lost("address", ""));
        assert_eq!(w.click("Use this"), ["view_press"]);
        assert_eq!(w.click("Try this address"), ["view_send"]);
        // A backup is only opened after a question.
        show(&mut w, lost("damaged", "Today, 7:52 PM"));
        assert!(w.click("Open the backup").is_empty());
        assert_eq!(w.click("Open it"), ["view_press"]);
    }

    #[test]
    fn hypixels_pages_ask_for_what_their_buttons_say() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let game = |id: &str, name: &str| {
            serde_json::json!({"id": id, "name": name, "note": "", "star": false, "mode": "a", "facts": [{"name": "Wins", "value": "4"}],
                "modes": [{"name": "Solo", "id": "a"}, {"name": "Doubles", "id": "b"}]})
        };
        let end = serde_json::json!({"won": true, "game": "Bed Wars", "mode": "Solo", "time": "1:02",
            "counts": [{"count": 3, "name": "Kills"}], "earned": ["+12 coins"], "again": "a"});
        let mut data = serde_json::json!({
            "games": [game("bedwars", "Bed Wars"), game("duels", "Duels")], "level": "84", "leads": true, "listed": true,
            "party": [{"name": "Robin", "lead": true, "own": true}, {"name": "Wren", "lead": false, "own": false}],
            "friends": [{"name": "Finch", "place": "Lobby"}], "asks": [{"name": "Owl", "party": true}], "end": end});
        let put = |w: &mut Walk, name: &str, all: &serde_json::Value| {
            w.facts.insert(name.into(), value(all));
            w.wait();
        };
        w.info.status = Status::Quick;
        put(&mut w, "hypixel", &data);
        w.ui.set_state("app", "hypixel".into());
        w.ui.set_state("page", "app".into());
        w.wait();
        assert_eq!(w.click("Play again"), ["app_press", "resume"]);
        assert!(w.click("Another game").is_empty());
        assert_eq!(w.click("Bed Wars, Doubles"), ["app_press"]);
        assert!(w.click("Duels").is_empty());
        assert_eq!(w.click("Play Duels"), ["app_press", "resume"]);
        assert!(w.click("People").is_empty());
        assert_eq!(w.click("Remove, Wren"), ["app_press"]);
        data["end"] = serde_json::Value::Null;
        put(&mut w, "hypixel", &data);

        // The same over the real menu, and its shop.
        w.info.status = Status::View;
        w.ui.set_state("hy_page", "Play".into());
        let slot = |id: i32| serde_json::json!({"id": id, "full": false});
        let slots = |from: i32, to: i32| (from..to).map(slot).collect::<Vec<_>>();
        let mut view = serde_json::json!({"kind": "chest", "title": "Game Menu", "own": false, "said": "", "home": false,
            "bag": slots(9, 36), "hot": slots(0, 9), "slots": slots(300, 354),
            "page": {"page": "home", "slots": {"duels": 312}, "playing": {"duels": "7"}, "more": [{"id": 313, "name": "TNT Games"}]}});
        put(&mut w, "view", &view);
        assert_eq!(w.click("Play Duels"), ["app_press", "view_close"]);
        let pieces = |w: &Walk| -> Vec<String> {
            let all = w.ui.pieces().into_iter();
            all.filter(|p| p.3).map(|p| p.0).collect()
        };
        assert!(pieces(&w).contains(&"press 312".into()));
        assert!(w.click("Everything else").is_empty());
        assert!(pieces(&w).contains(&"press 313".into()));
        view["page"] = serde_json::json!({"page": "shop", "title": "Item shop", "tabs": [{"id": 300, "name": "Quick Buy", "on": true}],
            "have": [{"coin": "iron", "count": 4}], "more": [], "goods": [
                {"id": 319, "name": "Wool", "count": 16, "coin": "iron", "costs": 4, "short": 0, "note": ""},
                {"id": 320, "name": "Shears", "count": 1, "coin": "iron", "costs": 20, "short": 16, "note": ""}]});
        put(&mut w, "view", &view);
        for one in ["press 300", "press 319", "slot 319", "press 320"] {
            assert!(pieces(&w).contains(&one.into()), "{one}");
        }
        // The chest is one press away, and so is the way back.
        assert!(w.click("Show the chest").is_empty());
        assert!(pieces(&w).contains(&"slot 353".into()));
        assert!(w.click("Show the page").is_empty());
        assert!(!pieces(&w).contains(&"slot 353".into()));
    }

    #[test]
    fn online_play_shows_only_where_a_server_is_known_and_asks_before_it_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let put = |w: &mut Walk, all: &serde_json::Value| {
            w.facts.insert("online".into(), value(all));
            w.wait();
        };
        let has = |w: &Walk, what: &str| w.ui.controls().iter().any(|c| c.0 == what);
        w.info.status = Status::Paused;
        w.wait();
        assert!(!has(&w, "Online Play"));
        let person =
            |id: &str, name: &str| serde_json::json!({"id": id, "name": name, "own": id == "1"});
        let mut data = serde_json::json!({
            "there": true, "state": "off", "why": "", "said": "", "me": null, "seen": true, "place": false, "show": true, "open": true,
            "look": {"cape": "", "hat": "", "wings": "", "shoulder": "", "companion": ""}, "own": [], "friends": [], "asks": [], "blocked": [], "invites": [], "party": [], "leads": false, "went": null});
        put(&mut w, &data);
        assert!(w.click("Online Play").is_empty());
        assert_eq!(w.click("Turn on"), ["online_do"]);
        assert!(!has(&w, "Delete everything"));
        assert!(w.click("Friends").is_empty());
        assert!(has(&w, "See what it does"));

        data["state"] = "on".into();
        data["party"] = serde_json::json!([person("1", "Robin"), person("2", "Wren")]);
        data["leads"] = true.into();
        data["asks"] = serde_json::json!([person("3", "Owl")]);
        data["friends"] = serde_json::json!([{"id": "4", "name": "Finch", "online": true, "party": false, "place": "", "with": false}]);
        put(&mut w, &data);
        for one in ["Accept, Owl", "Invite, Finch", "Remove, Wren", "Leave"] {
            assert_eq!(w.click(one), ["online_do"], "{one}");
        }
        assert!(w.click("Look").is_empty());
        assert_eq!(w.click("Night"), ["online_do"]);
        // Something from the store, and its emotes beside the free ones.
        assert!(w.click("Pets").is_empty());
        let own = |id: &str| {
            let c = cosmetics::get(id).unwrap();
            serde_json::json!({"id": c.id, "name": c.name, "kind": c.kind})
        };
        data["own"] = serde_json::json!([own("companion_little_ghost"), own("emote_cheer")]);
        put(&mut w, &data);
        assert_eq!(w.click("Little ghost"), ["online_do"]);
        assert!(w.click("Your data").is_empty());
        assert!(w.click("Delete everything").is_empty());
        assert_eq!(w.click("Delete it"), ["online_do"]);

        // A question of the party waits in the pause menu.
        w.ui.set_state("page", "".into());
        data["went"] = serde_json::json!({"name": "Wren", "place": "Hypixel"});
        data["invites"] = serde_json::json!([person("5", "Lark")]);
        put(&mut w, &data);
        assert_eq!(w.click("Join, Hypixel"), ["online_do"]);
        assert_eq!(w.click("Not now, Lark"), ["online_do"]);
        w.ui.set_state("app", "emotes".into());
        w.ui.set_state("page", "app".into());
        w.wait();
        assert_eq!(w.click("Sit"), ["online_do", "resume"]);
        assert_eq!(w.click("Cheer"), ["online_do", "resume"]);
    }

    #[test]
    fn recipes_move_items_only_where_the_game_allows_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.info.status = Status::View;
        let slot = |id: i32| serde_json::json!({"id": id, "full": false});
        let slots = |from: i32, to: i32| (from..to).map(slot).collect::<Vec<_>>();
        for own in [true, false] {
            for (kind, does) in [
                ("crafting", "Lay out Stick, 2 Planks"),
                ("brewing", "Put in 2 Planks"),
            ] {
                let view = serde_json::json!({
                    "kind": kind, "title": "Place", "own": own, "levels": 3, "note": "", "with": "",
                    "craft": slots(1, 10), "result": slot(0), "slots": slots(0, 4), "at": 0,
                    "bag": slots(27, 54), "hot": slots(54, 63),
                    "recipes": [{
                        "id": 0, "icon": 0, "first": 1, "name": "Stick", "needs": "2 Planks",
                        "effect": "", "open": true,
                    }],
                });
                w.facts = [("view".to_string(), value(&view))].into();
                w.wait();
                if own && kind == "crafting" {
                    w.click("Recipes");
                    w.wait();
                }
                // On a server the list only shows what can be made.
                assert_eq!(w.ui.controls().iter().any(|c| c.0 == does), own);
                if own {
                    assert_eq!(w.click(does), ["view_press"]);
                }
            }
        }
    }

    #[test]
    fn chat_can_be_searched_and_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let view = serde_json::json!({"kind": "chat", "text": "", "ideas": [], "more": 0});
        let log = serde_json::json!({
            "lines": [{
                "id": 4, "time": "14:02", "text": "<Robin> gg", "by": "Robin", "mention": false,
                "runs": [{"text": "<Robin> ", "color": "#ffffff"}, {"text": "gg", "color": "#7be08a", "under": true}],
            }],
            "older": true, "words": ["lucky"], "players": [], "hidden": 2,
        });
        let looks = serde_json::json!({
            "size": 14, "width": 480, "closed": 180, "open": 360, "opacity": 1,
            "times": true, "clear": false,
        });
        w.info.status = Status::View;
        w.facts = [
            ("view".to_string(), value(&view)),
            ("chat_log".into(), value(&log)),
            ("messages".into(), value(&looks)),
        ]
        .into();
        w.wait();
        // The game hears which part of a message the pointer is over.
        let all = w.ui.seen();
        let line = all.iter().find(|p| p.0 == "line 4").unwrap().1;
        for (x, run) in [(4., 0), (74., 1)] {
            w.ui.pointer_moved(Some([line.x + x, line.y + line.h / 2.]));
            assert_eq!(w.ui.run_at_pointer(), Some(("line 4".into(), run)));
        }
        assert_eq!(w.click("Show older messages"), ["chat_older"]);
        w.click("Search chat");
        assert!(w.ui.typing());
        w.ui.insert("gg");
        assert_eq!(w.done(), ["chat_find"]);
        assert_eq!(w.click("Players"), ["chat_find"]);
        assert_eq!(w.click("Copy <Robin> gg"), ["copy"]);
        assert_eq!(w.click("Copy as picture"), ["chat_picture"]);
        w.click("Hide messages like these");
        assert_eq!(w.ui.state("hide_text").text().as_ref(), "gg");
        assert_eq!(w.click("Hide"), ["chat_hide"]);
        assert_eq!(w.click("Show messages with lucky again"), ["chat_unhide"]);
        w.click("Close the search");
        assert!(!w.ui.controls().iter().any(|c| c.0 == "Players"));
    }

    #[test]
    fn a_book_takes_several_lines() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let view = serde_json::json!({
            "kind": "book", "title": "", "write": true, "signing": false,
            "page": 1, "pages": 1, "lines": [],
        });
        w.info.status = Status::View;
        w.facts = [("view".to_string(), value(&view))].into();
        w.wait();
        assert!(w.ui.typing());
        w.ui.insert("One");
        w.ui.press(Press::Enter);
        w.ui.insert("Two");
        w.wait();
        assert_eq!(w.ui.state("leaf").text().as_ref(), "One\nTwo");
        w.ui.press(Press::Up);
        w.ui.insert("!");
        w.wait();
        assert_eq!(w.ui.state("leaf").text().as_ref(), "One!\nTwo");
        assert!(w.done().contains(&"view_text".to_string()));
    }

    #[test]
    fn ctrl_f_goes_to_the_search() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        for _ in 0..2 {
            w.ui.shortcut("ctrl+f");
            w.wait();
            assert!(w.ui.typing());
            w.ui.insert("vsync");
            assert_eq!(w.ui.state("query").text().as_ref(), "vsync");
            w.wait();
            w.ui.shortcut("escape");
            w.wait();
            w.click("Menus");
            assert!(!w.ui.typing());
        }
    }

    #[test]
    fn numbers_can_be_typed() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.click("Settings");
        w.click("Field of view, 70°, type a value");
        assert!(w.ui.typing());
        w.ui.insert("85");
        w.ui.press(Press::Enter);
        w.done();
        assert_eq!(w.options.lens("fov"), 85.);
        // Going somewhere else keeps the number too.
        w.click("Field of view, 85°, type a value");
        w.ui.insert("200");
        w.click("Menus");
        assert_eq!(w.options.lens("fov"), 120.);
    }

    #[test]
    fn leaving_a_server_asks_first_if_the_player_wants_that() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        w.options.press("leave_ask");
        // Never in the player's own world.
        assert_eq!(w.click("Save and quit"), ["quit"]);
        let here = serde_json::json!({"server": "play.example.org", "name": "Example"});
        w.facts = [("here".to_string(), value(&here))].into();
        w.wait();
        assert!(w.click("Disconnect").is_empty());
        w.click("Cancel");
        assert!(w.click("Disconnect").is_empty());
        w.ui.press(Press::Tab { back: true });
        w.ui.press(Press::Enter);
        assert_eq!(w.done(), ["quit"]);
    }

    #[test]
    fn a_crosshair_is_drawn_in_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let facts = serde_json::json!({
            "plugins": [{"id": "crosshair", "name": "Crosshair", "note": "", "group": "HUD", "hud": true, "first": true, "on": true, "settings": [
                {"id": "plugin.crosshair.drawing", "label": "Drawing", "kind": "drawing", "text": "v", "choices": ["v"], "picture": "", "pictures": [""], "pen": 1.0, "pens": [1.0]}]}],
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.wait();
        w.click("Settings");
        w.click("HUD");
        w.click("Settings of Crosshair");
        w.ui.pointer_moved(Some([800., 400.]));
        w.ui.wheel(0., 300.);
        w.wait();
        w.point("Your drawing", 0.1);
        w.ui.pointer_down();
        assert_eq!(w.done(), ["option_draw"]);
        w.ui.pointer_moved(Some([0., 0.]));
        assert_eq!(w.done(), ["option_draw"]);
        w.ui.pointer_up();
        assert!(w.done().is_empty());
        w.click("Circles");
        w.point("Your drawing", 0.1);
        w.ui.pointer_down();
        assert_eq!(w.done(), ["option_circle"]);
        w.ui.pointer_up();
    }

    #[test]
    fn a_theme_for_the_hud_is_made_in_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Walk::new(dir.path());
        let facts = serde_json::json!({
            "fonts": [{"name": "Georgia"}, {"name": "Verdana"}],
            "plugins": [{"id": "fps", "name": "Frames", "note": "", "group": "HUD", "hud": true, "first": true, "on": true, "settings": [
                {"id": "plugin.fps.look_size", "label": "Scale", "kind": "slider", "text": "1x", "at": 0.2, "step": 0.1}]}],
        });
        let facts = facts.as_object().unwrap().iter();
        w.facts = facts.map(|(k, v)| (k.clone(), value(v))).collect();
        w.wait();
        let sees = |w: &Walk, what: &str| w.ui.shown_text().iter().any(|t| t.contains(what));
        w.click("Settings");
        w.click("HUD");
        w.click("Theme");
        w.click("Classic theme");
        w.click("Make your own");
        assert!(sees(&w, "Saves by itself"));
        w.click("Sky colors");
        w.click("Minecraft letters");
        w.click("Any font you have, closed");
        w.click("Find a font");
        w.ui.insert("georg");
        w.wait();
        assert!(!sees(&w, "Verdana"));
        w.click("Georgia font");
        let look = |w: &Walk, of: &str, id: &str| w.options.looks()[of].field(id);
        assert_eq!(&*look(&w, "", "font").text(), "Georgia");
        w.click("Back to the HUD");
        // One plugin can look different.
        w.click("Settings of Frames");
        w.click("Theme, closed");
        w.click("Theme of Frames, The HUD, My theme");
        w.click("Its own");
        w.click("Round corners");
        assert!(look(&w, "fps", "corner").num() > look(&w, "", "corner").num());
        w.click("Theme of Frames, Its own");
        w.click("Same as the HUD");
        assert!(!w.options.looks().contains_key("fps"));
    }

    #[test]
    fn a_broken_theme_falls_back_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        assert!(theme(Some(dir.path())).unwrap().1.is_empty());
        std::fs::write(
            dir.path().join(FILE),
            "theme { api: 1 name: \"x\" } nonsense",
        )
        .unwrap();
        let (used, why) = theme(Some(dir.path())).unwrap();
        assert!(used.has_screen(SCREEN) && !why.is_empty());
    }
}
