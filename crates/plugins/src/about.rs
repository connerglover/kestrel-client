//! A plugin's description, which sits in its file and can be read without running it.
use crate::{Result, live::SETTINGS, sketch};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};
use wasmparser::{Parser, Payload};

pub const MODULE_LIMIT: u64 = 512 * 1024;
const ABOUT_LIMIT: usize = 32 * 1024;
/// How many settings a plugin can have. Its code gets the first `SETTINGS`, and Kestrel and
/// the theme read the rest.
const MOST: usize = 160;
const _: () = assert!(MOST > SETTINGS);
/// Parts of the game a plugin can ask to see, and how the launcher says it.
pub const READS: &[(&str, &str)] = &[
    ("keys", "when you move, jump and click"),
    ("player", "your position and condition"),
    ("items", "your items and effects"),
    ("world", "the time, weather and place you are in"),
    ("server", "the server's address and your ping"),
    ("fight", "your own hits"),
    ("aim", "whether you aim at someone in reach and draw a bow"),
    ("frames", "how long frames take"),
    ("card", "how busy your graphics card is"),
    ("places", "the places you marked in your notes"),
    ("news", "short messages from Kestrel"),
    ("wheel", "when you turn the mouse wheel"),
    ("sounds", "which sounds you hear"),
    ("block", "the block in front of you"),
    ("creatures", "which kinds of creatures you see"),
    ("duel", "your attack charge, shield, totems and item waits"),
    (
        "sky",
        "what Hypixel SkyBlock shows about you, such as coins, mana and tasks",
    ),
];
/// Everything a plugin can change, and the lowest and highest value.
/// Nothing here moves, aims or acts for the player beyond holding the sprint
/// or sneak key, which the player switches themselves.
pub const CHANGES: &[(&str, f32, f32)] = &[
    ("zoom", 1., 50.),
    // How much slower the mouse gets with it, 1 being as much as the zoom.
    ("zoom_slow", 0., 1.),
    ("zoom_glide", 0., 1.),
    // The wheel is for the zoom, and not for the hotbar.
    ("zoom_wheel", 0., 1.),
    // How much each of these widens or narrows the view, 1 being as usual.
    ("fov_sprint", 0., 1.),
    ("fov_speed", 0., 1.),
    ("fov_bow", 0., 1.),
    ("fov_fly", 0., 1.),
    // How much the world moves with each step. The hand keeps moving.
    ("bob_view", 0., 1.),
    ("bright", 0., 1.),
    ("time", 0., 24000.),
    // 0 is clear, 1 the world's own, 2 rain and 3 a storm.
    ("rain", 0., 3.),
    ("look_around", 0., 3.),
    // A camera that flies while the player stays: whether its keys are held, and how it flies. See Free.java.
    ("free_camera", 0., 1.),
    ("free_steer", 0., 1.),
    ("free_style", 0., 1.),
    ("free_speed", 0.1, 5.),
    ("free_rise", 0.1, 5.),
    ("free_through", 0., 2.),
    ("free_view", 0., 2.),
    ("free_set", 0., 127.),
    // How items in the hotbar move: 1 smooth, 2 bouncy. See Bar.java.
    ("hotbar_moves", 0., 2.),
    ("hotbar_much", 0.25, 2.),
    ("hotbar_chosen", 1., 1.5),
    ("hotbar_tilt", 0., 1.),
    ("sprint", 0., 1.),
    ("sneak", 0., 1.),
    ("old_swing", 0., 1.),
    ("old_pose", 0., 1.),
    ("old_third", 0., 1.),
    // Which items those are about, one bit for each. See Old.java.
    ("old_items", 0., 127.),
    // One bit for each kind of pose, and how many ms a change of pose takes. See Limbs.java.
    ("limbs", 0., 127.),
    ("limbs_glide", 0., 400.),
    ("hurt_shake", 0., 1.),
    ("hurt_color", 0., 16777215.),
    ("hurt_strength", 0., 1.),
    // For players, where they get a color of their own.
    ("hurt_players", 0., 16777215.),
    ("fire_height", 0., 1.),
    ("blur", 0., 1.),
    ("outline_color", 0., 16777215.),
    ("outline_strength", 0., 1.),
    ("outline_width", 1., 10.),
    ("outline_fill", 0., 1.),
    ("outline_face", 0., 1.),
    ("crosshair", 0., 7.),
    ("crosshair_color", 0., 16777215.),
    ("crosshair_size", 1., 20.),
    ("crosshair_gap", 0., 12.),
    ("crosshair_width", 1., 6.),
    ("crosshair_dot", 0., 1.),
    ("crosshair_outline", 0., 3.),
    ("crosshair_strength", 0., 1.),
    ("crosshair_blend", 0., 1.),
    ("crosshair_contrast", 0., 1.),
    ("crosshair_third", 0., 1.),
    ("particles", 0., 10.),
    // One bit for those of critical hits and one for those of enchanted ones.
    ("always_hits", 0., 3.),
    ("creature_size", 0.25, 2.),
    ("cape_wave", 0., 2.),
    // 1 lies on the ground, and 2 always faces the player.
    ("drop_style", 0., 2.),
    ("drop_size", 0.25, 3.),
    // One bit for each number that stays on the HUD. See Records.java.
    ("stats_shown", 0., 255.),
    ("tnt_timer", 0., 1.),
    ("shine_color", 0., 16777215.),
    ("chunk_lines", 0., 1.),
    // The color of what was selected with WorldEdit, plus 1. See Cut.java.
    ("selection", 0., 16777216.),
    // Which sound a defeated enemy makes. See Marks.java.
    ("kill_sound", 0., 6.),
    // How loud these sounds are next to the rest. See Ears.java.
    ("loud_explosions", 0., 2.),
    ("loud_fuses", 0., 2.),
    ("loud_rain", 0., 2.),
    ("loud_thunder", 0., 2.),
    ("loud_steps", 0., 2.),
    ("loud_hurt", 0., 2.),
    ("loud_bows", 0., 2.),
    ("loud_orbs", 0., 2.),
    ("loud_anvils", 0., 2.),
    ("loud_doors", 0., 2.),
    ("loud_portals", 0., 2.),
    ("loud_endermen", 0., 2.),
    ("loud_notes", 0., 2.),
    ("loud_fireworks", 0., 2.),
    ("loud_pistons", 0., 2.),
    ("loud_carts", 0., 2.),
    // Slots react to passing over them and to the wheel. Kestrel sets it from its own setting.
    ("quick_items", 0., 1.),
    // No terrain beyond what the server sends. Kestrel's own setting too. See Terrain.java.
    ("match_view", 0., 1.),
    // How far the player looks up and down next to left and right, from Kestrel's own setting.
    ("up_down", 0.1, 2.),
    // Minecraft's music stops. Kestrel sets it while the player listens to something else.
    ("quiet", 0., 1.),
    // 1 hides the player's own name, and 2 everyone's.
    ("hide_names", 0., 2.),
    ("hide_skins", 0., 1.),
    ("hide_address", 0., 1.),
    // What an item can do shows below its name.
    ("item_details", 0., 1.),
    ("hitboxes", 0., 1.),
    // One bit for each part and each kind of creature. See Extras.java for this and the rest of its kind.
    ("hitbox_parts", 0., 7.),
    ("hitbox_kinds", 0., 15.),
    ("hitbox_color", 0., 16777215.),
    ("hitbox_width", 1., 6.),
    ("hide_things", 0., 255.),
    ("hide_overlays", 0., 15.),
    // The player's own shots, until they are out of the way.
    ("hide_early", 0., 1.),
    // In blocks. 0 is as far as the game draws them.
    ("far_players", 0., 256.),
    ("far_creatures", 0., 256.),
    ("far_things", 0., 256.),
    ("mount_strength", 0., 1.),
    ("name_back", 0., 1.),
    ("name_shadow", 0., 1.),
    // No labels while the HUD is hidden.
    ("name_hud", 0., 1.),
    // 1 turns the wheel around, 2 leaves the hotbar alone and 3 stops at its ends.
    ("wheel_way", 0., 3.),
    // The view tilts towards where a hit came from.
    ("tilt_side", 0., 1.),
    // Red corners.
    ("edge_red", 0., 1.),
    // A short sound, each time this changes to another one than 0. See Extras.java.
    ("ring", 0., 5.),
    // Places from the notes, in the world.
    ("marks", 0., 1.),
    ("marks_beam", 0., 1.),
    ("marks_size", 0.5, 2.),
    ("marks_color", 0., 16777215.),
    ("marks_far", 0., 10000.),
    // The pointer stays where it was between two screens, and Kestrel is quieter while
    // another window is in front. Both are Kestrel's own settings.
    ("keep_cursor", 0., 1.),
    // The F3 screen opens by itself, with its frame graph (1) and where the time goes (2), and
    // the crosshair stays while it is open. See Facts.java.
    ("debug_open", 0., 1.),
    ("debug_graphs", 0., 3.),
    ("debug_plain", 0., 1.),
    ("away_volume", 0., 1.),
    // Which colors are hard to see, and how far they move. See Colors.java.
    ("color_eyes", 0., 3.),
    ("color_help", 0., 1.),
    ("own_name", 0., 1.),
    ("name_size", 0.5, 2.),
    ("ping_numbers", 0., 1.),
    ("board_hidden", 0., 1.),
    ("board_numbers", 0., 1.),
    ("chat_times", 0., 1.),
    ("chat_clear", 0., 1.),
    ("chat_long", 0., 1.),
    // How many seconds a message stays, and a sound when it has the player's name.
    ("chat_stay", 0., 60.),
    ("chat_ring", 0., 5.),
    ("chat_joins", 0., 1.),
    ("chat_awards", 0., 1.),
    ("chat_tabs", 0., 1.),
    ("chat_faces", 0., 1.),
    // Shows as many messages as the open chat, however old.
    ("chat_peek", 0., 1.),
    // The same message again joins the last one.
    ("chat_compact", 0., 1.),
    // Kestrel writes in the chat what the player set up in one of its own plugins. See says.rs.
    ("speaks", 0., 1.),
    ("hand_x", -50., 50.),
    ("hand_y", -50., 50.),
    ("hand_size", 0.4, 1.5),
    ("hand_swords", 0., 1.),
    // The other hand, since Minecraft 1.9.
    ("other_x", -50., 50.),
    ("other_y", -50., 50.),
    ("other_size", 0.4, 1.5),
    ("crosshair_tint", 0., 16777215.),
    ("crosshair_grow", 1., 2.),
    ("crosshair_spread", 0., 12.),
    ("crosshair_mark", 0., 1.),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Toggle,
    Slider,
    Choice,
    /// Written as #rrggbb.
    Color,
    /// A key or mouse button, as the game numbers them. 0 is none.
    Key,
    /// Lines and circles as in `sketch`, or 15 by 15 points as 57 hexadecimal digits. The
    /// choices are ones to begin with.
    Drawing,
    /// Words of the player's own. Only Kestrel reads them.
    Text,
}
/// How long those can be, which is what a chat message has room for.
const WORDS: usize = 100;

/// How many places a drawing has on each side.
pub const GRID: usize = 15;
/// The digits of a drawing. The last three bits are left empty.
const DIGITS: usize = (GRID * GRID).div_ceil(4);
/// The places of a drawing from the top left, row by row.
pub fn drawn(code: &str) -> Option<Vec<bool>> {
    if code.len() != DIGITS {
        return None;
    }
    let mut all = Vec::with_capacity(DIGITS * 4);
    for c in code.chars() {
        let n = c.to_digit(16)?;
        all.extend((0..4).rev().map(|i| n >> i & 1 != 0));
    }
    let spare = all.split_off(GRID * GRID);
    (!spare.contains(&true)).then_some(all)
}
pub fn code(places: &[bool]) -> String {
    let digit =
        |four: &[bool]| (0..4).fold(0, |n, i| n * 2 + u32::from(four.get(i) == Some(&true)));
    let digits = places
        .chunks(4)
        .map(|four| char::from_digit(digit(four), 16));
    digits.flatten().collect()
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub label: String,
    pub kind: Kind,
    pub default: Value,
    /// A heading above it, for the first setting of a part.
    #[serde(default)]
    pub under: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub choices: Vec<String>,
    /// An earlier setting without which this one does nothing, and which of its
    /// choices count. A switch has to be on.
    #[serde(default)]
    pub needs: Vec<String>,
    /// As for the whole plugin.
    #[serde(default)]
    pub versions: Vec<String>,
    /// It isn't for the version of Minecraft that runs, see [`About::fit`].
    #[serde(skip)]
    pub hidden: bool,
}
/// A screen of a plugin's own. It always has Kestrel's frame, with the plugin's
/// name on it, so that nothing can pose as Kestrel or as the game.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    /// One of `ICONS`.
    #[serde(default)]
    pub icon: String,
    pub width: u32,
    pub height: u32,
    /// The setting with the key that opens it.
    #[serde(default)]
    pub key: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub id: String,
    pub name: String,
    /// One sentence.
    pub note: String,
    /// The heading it is listed under.
    pub group: String,
    /// What else people call it, for the search.
    #[serde(default)]
    pub words: String,
    /// Such as 1.2.0. Kestrel only shows it.
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    /// The versions of Minecraft it is for. All of them if it names none.
    #[serde(default)]
    pub versions: Vec<String>,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Which of the settings in `LOOK` it has. All of them unless it says so.
    #[serde(default)]
    pub look: Option<Vec<String>>,
    /// How large it can be in the pause menu, its usual size first.
    #[serde(default)]
    pub sizes: Vec<String>,
    #[serde(default)]
    pub screen: Option<Screen>,
    /// What its colors mean, such as "Green, orange or red, by how good it is."
    /// With this the player can choose one color instead.
    #[serde(default)]
    pub colors: String,
    /// The unit of its numbers, such as ms. With this the player can hide it.
    #[serde(default)]
    pub unit: String,
    /// Its name stays hidden until the player wants it, because the value or its unit
    /// already says what it is, such as 240 FPS.
    #[serde(default)]
    pub nameless: bool,
    /// Whether it is on until the player decides.
    #[serde(default)]
    pub on: bool,
    /// Runs as often as plugins that use keys, for things that move with the view.
    #[serde(default)]
    pub quick: bool,
}

/// What every plugin on the HUD has after its own settings. Kestrel adds them and
/// hands them to the theme, and the plugin itself doesn't know about them.
const LOOK: &str = r##"[
    {"id": "look_label", "label": "Name", "kind": "toggle", "default": true},
    {"id": "look_unit", "label": "Unit", "kind": "toggle", "default": true},
    {"id": "look_colors", "label": "Colors", "kind": "choice", "default": "From the plugin", "choices": ["From the plugin", "One color"]},
    {"id": "look_size", "under": "Size and position", "label": "Scale", "note": "Beside the scale of the whole HUD.", "kind": "slider", "default": 1.0, "min": 0.5, "max": 3, "step": 0.05, "unit": "x"}
]"##;
/// What a plugin's `look` can name. The theme of the HUD decides about the last three.
const NAMED: [&str; 5] = ["size", "word", "back", "color", "shadow"];
/// Pictures for a plugin's screen.
pub const ICONS: [&str; 16] = [
    "plugin", "check", "chest", "clock", "eye", "heart", "map", "music", "note", "play", "player",
    "shield", "star", "stats", "trophy", "world",
];
/// The versions of Minecraft that Kestrel has.
pub const GAMES: [&str; 2] = ["1.8.9", "26.4.1"];
/// The group of plugins that show in the pause menu instead of on the HUD.
pub const PAUSE: &str = "Pause menu";
/// Sizes there: small, two beside each other, and two by two.
pub const SIZES: [&str; 3] = ["small", "wide", "large"];
const LOOKING: [&str; 3] = ["HUD", "Movement", "SkyBlock"];
pub(crate) fn look() -> Vec<Setting> {
    serde_json::from_str(LOOK).unwrap_or_default()
}

pub fn plain(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.len() <= most && !text.chars().any(char::is_control)
}
fn name(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    (1..=32).contains(&text.len()) && text.bytes().all(fits) && !text.as_bytes()[0].is_ascii_digit()
}
pub fn color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let plain = digits.bytes().all(|b| b.is_ascii_hexdigit());
    plain.then(|| u32::from_str_radix(digits, 16).ok())?
}

impl Setting {
    /// The nearest value this setting allows, or nothing for the wrong kind of value.
    pub fn fit(&self, value: &Value) -> Option<Value> {
        match self.kind {
            Kind::Toggle => value.as_bool().map(Value::from),
            Kind::Slider => {
                let n = value.as_f64()?.clamp(self.min, self.max);
                let n = self.min + ((n - self.min) / self.step).round() * self.step;
                Some(((n.min(self.max) * 1e6).round() / 1e6).into())
            }
            Kind::Choice => {
                let text = value.as_str()?;
                let known = self.choices.iter().any(|c| c == text);
                known.then(|| text.into())
            }
            Kind::Color => {
                let n = color(value.as_str()?)?;
                Some(format!("#{n:06x}").into())
            }
            Kind::Drawing => sketch::fit(value.as_str()?, &self.choices).map(Value::from),
            Kind::Text => {
                let text = value.as_str()?.chars().filter(|c| !c.is_control());
                Some(text.take(WORDS).collect::<String>().into())
            }
            // Mouse buttons are negative.
            Kind::Key => {
                let n = value.as_i64()?;
                (-100..1000).contains(&n).then(|| n.into())
            }
        }
    }
    /// How the plugin itself sees a value.
    pub fn number(&self, value: &Value) -> f32 {
        match self.kind {
            Kind::Toggle => f32::from(value == &Value::Bool(true)),
            Kind::Slider | Kind::Key => value.as_f64().unwrap_or(0.) as f32,
            Kind::Choice => {
                let at = self.choices.iter().position(|c| value == c.as_str());
                at.unwrap_or(0) as f32
            }
            Kind::Color => value.as_str().and_then(color).unwrap_or(0) as f32,
            // One number has no room for it.
            Kind::Drawing | Kind::Text => 0.,
        }
    }
    fn check(&self) -> Result<()> {
        let unique: BTreeSet<_> = self.choices.iter().collect();
        let sound = match self.kind {
            Kind::Slider => {
                let finite = [self.min, self.max, self.step]
                    .iter()
                    .all(|n| n.is_finite());
                finite && self.min < self.max && self.step > 0. && self.step <= self.max - self.min
            }
            Kind::Choice => {
                (2..=16).contains(&unique.len())
                    && unique.len() == self.choices.len()
                    && self.choices.iter().all(|c| plain(c, 32))
            }
            Kind::Drawing => self.choices.iter().all(|c| sketch::fit(c, &[]).is_some()),
            _ => true,
        };
        let text = plain(&self.label, 48)
            && (self.under.is_empty() || plain(&self.under, 32))
            && (self.note.is_empty() || plain(&self.note, 160))
            && self.unit.len() <= 12;
        if !sound
            || !text
            || !name(&self.id)
            || self.fit(&self.default).as_ref() != Some(&self.default)
        {
            return Err(format!("Its setting {} isn't written correctly.", self.id));
        }
        Ok(())
    }
}

/// Check the parts of a description that a list of plugins repeats.
pub fn listed(
    id: &str,
    title: &str,
    note: &str,
    reads: &[String],
    changes: &[String],
) -> Result<()> {
    if !name(id) || !plain(title, 32) || !plain(note, 160) {
        return Err("It needs an id, a name and a note.".into());
    }
    if let Some(what) = reads.iter().find(|r| !READS.iter().any(|k| k.0 == **r)) {
        return Err(format!("It wants to see {what}, which doesn't exist."));
    }
    if let Some(what) = changes.iter().find(|c| !CHANGES.iter().any(|k| k.0 == **c)) {
        return Err(format!("It wants to change {what}, which doesn't exist."));
    }
    Ok(())
}
fn join(all: &[&str]) -> String {
    match all.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}
/// What a plugin can see, such as "your own hits and your items".
fn seen(reads: &[String]) -> String {
    let known = READS.iter().filter(|r| reads.iter().any(|a| a == r.0));
    join(&known.map(|r| r.1).collect::<Vec<_>>())
}
/// What it can do, such as "change how the game looks".
fn does(changes: &[String]) -> String {
    let holds = |c: &String| c == "sprint" || c == "sneak";
    let speaks = |c: &String| c == "speaks";
    let mut does = Vec::new();
    if changes.iter().any(|c| !holds(c) && !speaks(c)) {
        does.push("change how the game looks");
    }
    if changes.iter().any(holds) {
        does.push("hold sprint or sneak for you");
    }
    if changes.iter().any(speaks) {
        does.push("write in the chat for you");
    }
    join(&does)
}
/// Both in sentences for the player.
pub fn sees(reads: &[String], changes: &[String]) -> String {
    let (seen, does) = (seen(reads), does(changes));
    let mut all = Vec::new();
    if !seen.is_empty() {
        all.push(format!("It can see {seen}."));
    }
    if !does.is_empty() {
        all.push(format!("It can {does}."));
    }
    all.join(" ")
}
fn sentence(text: String) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}
/// What to know before saying yes to a plugin, each a kind, a heading and a sentence.
/// `old` is what the version in use can see and change. Kinds that begin with "new"
/// are what this one adds to that.
pub fn asks(
    reads: &[String],
    changes: &[String],
    old: Option<(&[String], &[String])>,
) -> Vec<(&'static str, &'static str, String)> {
    let mut all = Vec::new();
    let mut add = |kind, name, text: String| {
        if !text.is_empty() {
            all.push((kind, name, sentence(text)));
        }
    };
    let Some((had, did)) = old else {
        let or = |text: String, other: &str| if text.is_empty() { other.into() } else { text };
        let (seen, does) = (seen(reads), does(changes));
        add("see", "What it can see", or(seen, "Nothing about the game"));
        add(
            "change",
            "What it can change",
            or(does, "Nothing in the game"),
        );
        return all;
    };
    let split = |all: &[String], old: &[String]| -> (Vec<String>, Vec<String>) {
        all.iter().cloned().partition(|a| !old.contains(a))
    };
    let ((more, same), (new, still)) = (split(reads, had), split(changes, did));
    add("new see", "New: what it can see", seen(&more));
    add("new change", "New: what it can change", does(&new));
    add("see", "It sees as before", seen(&same));
    add("change", "It changes as before", does(&still));
    all
}

impl About {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let broken = |_| "This isn't a WebAssembly plugin.".to_string();
        let mut found = None;
        for part in Parser::new(0).parse_all(bytes) {
            if let Payload::CustomSection(s) = part.map_err(broken)?
                && s.name() == "kestrel"
                && found.replace(s.data()).is_some()
            {
                return Err("It describes itself twice.".into());
            }
        }
        let text = found.ok_or("It has no description, so it isn't a Kestrel plugin.")?;
        if text.len() > ABOUT_LIMIT {
            return Err("Its description is too long.".into());
        }
        let about: Self = serde_json::from_slice(text)
            .map_err(|e| format!("Its description isn't written correctly. {e}"))?;
        about.check()?;
        Ok(about)
    }
    /// Whether it is for this version of Minecraft.
    pub fn suits(&self, game: &str) -> bool {
        self.versions.is_empty() || self.versions.iter().any(|v| v == game)
    }
    /// Hide what does nothing in this version of Minecraft.
    pub fn fit(&mut self, game: &str) {
        for s in &mut self.settings {
            s.hidden = !s.versions.is_empty() && !s.versions.iter().any(|v| v == game);
        }
    }
    fn check(&self) -> Result<()> {
        listed(&self.id, &self.name, &self.note, &self.reads, &self.changes)?;
        if !plain(&self.group, 24) {
            return Err("It needs a group.".into());
        }
        let fits = |text: &str, most: usize| text.is_empty() || plain(text, most);
        if !fits(&self.words, 200) {
            return Err("Its other names are too long.".into());
        }
        if !fits(&self.version, 24) || !fits(&self.author, 40) {
            return Err("Its version or its author's name is too long.".into());
        }
        let mut named = { self.settings.iter() }
            .flat_map(|s| &s.versions)
            .chain(&self.versions);
        if !named.all(|v| GAMES.contains(&v.as_str())) {
            return Err(format!(
                "It can only be for Minecraft {}.",
                GAMES.join(" or ")
            ));
        }
        let ids: BTreeSet<_> = self.settings.iter().map(|s| &s.id).collect();
        if self.settings.len() > MOST || ids.len() != self.settings.len() {
            return Err("It has too many settings, or two with one id.".into());
        }
        for (i, s) in self.settings.iter().enumerate() {
            let Some((id, some)) = s.needs.split_first() else {
                continue;
            };
            let fits = |o: &Setting| match o.kind {
                Kind::Toggle => some.is_empty(),
                Kind::Choice => !some.is_empty() && some.iter().all(|c| o.choices.contains(c)),
                _ => false,
            };
            if !self.settings[..i].iter().any(|o| o.id == *id && fits(o)) {
                return Err(format!(
                    "Its setting {} needs one that isn't there before it.",
                    s.id
                ));
            }
        }
        let mut named = self.look.iter().flatten();
        if let Some(what) = named.find(|n| !NAMED.contains(&&***n)) {
            return Err(format!(
                "It wants a look setting {what}, which doesn't exist."
            ));
        }
        if !fits(&self.colors, 160) {
            return Err("What its colors mean is too long.".into());
        }
        if let Some(screen) = &self.screen {
            let keyed = |s: &Setting| s.id == screen.key && s.kind == Kind::Key;
            if !(280..=1000).contains(&screen.width) || !(160..=700).contains(&screen.height) {
                return Err("Its screen is too small or too large.".into());
            }
            if !screen.icon.is_empty() && !ICONS.contains(&&*screen.icon) {
                return Err(format!(
                    "It wants the picture {}, which doesn't exist.",
                    screen.icon
                ));
            }
            if !screen.key.is_empty() && !self.settings.iter().any(keyed) {
                return Err("The key for its screen isn't one of its settings.".into());
            }
        }
        if let Some(size) = self.sizes.iter().find(|s| !SIZES.contains(&&***s)) {
            return Err(format!("It wants the size {size}, which doesn't exist."));
        }
        self.settings.iter().try_for_each(Setting::check)
    }
    fn dress(&mut self) {
        if !self.hud() {
            return;
        }
        let mut all = look();
        match all.iter_mut().find(|s| s.id == "look_colors") {
            Some(s) if !self.colors.is_empty() => s.note.clone_from(&self.colors),
            _ => all.retain(|s| s.id != "look_colors"),
        }
        if self.unit.is_empty() {
            all.retain(|s| s.id != "look_unit");
        }
        if let Some(s) = all.iter_mut().find(|s| s.id == "look_label") {
            s.default = (!self.nameless).into();
        }
        if let Some(some) = &self.look {
            let has = |name: &str| some.iter().any(|n| n == name);
            all.retain(|s| match &*s.id {
                "look_label" => has("word"),
                "look_size" => has("size"),
                _ => true,
            });
        }
        all.retain(|s| self.setting(&s.id).is_none());
        self.settings.append(&mut all);
    }
    /// The setting with the key that opens its screen.
    pub fn opener(&self) -> Option<&Setting> {
        self.setting(&self.screen.as_ref()?.key)
    }
    /// Whether changing one of its settings turns it on, so that the change shows. Not
    /// for what others see, what some servers forbid and what only Kestrel itself does.
    pub fn wakes(&self) -> bool {
        let asks = |c: &String| ["speaks", "look_around", "free_camera"].contains(&&**c);
        let shows = self.hud() || self.group == "Game HUD";
        (shows || !self.changes.is_empty()) && !self.changes.iter().any(asks)
    }
    /// Whether its lines show on the HUD, with settings for how they look.
    pub fn hud(&self) -> bool {
        LOOKING.contains(&&*self.group)
    }
    /// Whether it has a widget in the pause menu.
    pub fn pauses(&self) -> bool {
        self.group == PAUSE || !self.sizes.is_empty()
    }
    /// What it adds to the game, such as "Lines on the HUD and a screen of its own".
    pub fn brings(&self) -> String {
        let mut all = Vec::new();
        if self.hud() {
            all.push("lines on the HUD");
        }
        if self.pauses() {
            all.push("a widget for the pause menu");
        }
        if self.screen.is_some() {
            all.push("a screen of its own");
        }
        sentence(join(&all))
    }
    pub fn setting(&self, id: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.id == id)
    }
}

/// A plugin's bytes, if the file has a reasonable size.
pub fn load(path: &Path) -> Result<Vec<u8>> {
    let failed = |e: std::io::Error| format!("It could not be read. {e}");
    let file = fs::File::open(path).map_err(failed)?;
    let mut bytes = Vec::new();
    file.take(MODULE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MODULE_LIMIT {
        return Err("It is too large.".into());
    }
    Ok(bytes)
}

/// Every plugin in some folders, by group and name. The first of two with one
/// id counts, so an added file can't replace one of Kestrel's.
pub fn folder(folders: &[&Path]) -> (Vec<(About, Vec<u8>)>, Vec<String>) {
    let (mut found, mut problems) = (Vec::<(About, Vec<u8>)>::new(), Vec::new());
    for folder in folders {
        let files = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut files: Vec<_> = files.map(|f| f.path()).collect();
        files.retain(|f| f.extension().is_some_and(|e| e == "wasm"));
        files.sort();
        for file in files.into_iter().take(200) {
            match load(&file).and_then(|b| Ok((About::read(&b)?, b))) {
                Ok(new) if found.iter().any(|f| f.0.id == new.0.id) => {}
                Ok(new) => found.push(new),
                Err(e) => {
                    let name = file.file_stem().unwrap_or_default().to_string_lossy();
                    problems.push(format!("The plugin {name} can't be used. {e}"));
                }
            }
        }
    }
    found.iter_mut().for_each(|f| f.0.dress());
    found.sort_by(|a, b| (&a.0.group, &a.0.name).cmp(&(&b.0.group, &b.0.name)));
    (found, problems)
}

/// Kestrel's own plugins together with those the player added.
#[derive(Default)]
pub struct Found {
    pub all: Vec<(About, Vec<u8>)>,
    /// The ones the player added.
    pub added: BTreeSet<String>,
    pub problems: Vec<String>,
}
pub fn gather(own: &Path, added: &Path) -> Found {
    let (first, _) = folder(&[own]);
    let (mut all, problems) = folder(&[own, added]);
    let mut added = BTreeSet::new();
    for (about, _) in &mut all {
        if first.iter().all(|p| p.0.id != about.id) {
            // Only the player turns on what someone else made.
            about.on = false;
            added.insert(about.id.clone());
        }
    }
    Found {
        added,
        all,
        problems,
    }
}

/// Whether a plugin could be used here, without keeping it.
pub fn check(bytes: &[u8], own: &[&About]) -> Result<About> {
    let about = About::read(bytes)?;
    if own.iter().any(|a| a.id == about.id) {
        return Err(format!("{} already comes with Kestrel.", about.name));
    }
    crate::Guest::new(about.clone(), bytes)?;
    Ok(about)
}
/// Whether a new version can see or change more than the one before.
pub fn grew(new: &About, old: &About) -> bool {
    let more = |new: &[String], old: &[String]| new.iter().any(|n| !old.contains(n));
    more(&new.reads, &old.reads) || more(&new.changes, &old.changes)
}
/// Put a plugin into the player's own folder, once it is known to work. The one
/// it replaces is kept, unless `keep` is off.
pub fn put(bytes: &[u8], own: &[&About], folder: &Path, keep: bool) -> Result<About> {
    let about = check(bytes, own)?;
    let failed = |e: std::io::Error| format!("It could not be saved. {e}");
    fs::create_dir_all(folder).map_err(failed)?;
    let place = folder.join(format!("{}.wasm", about.id));
    let old = files_of(&about.id, folder);
    if old == [place.clone()] && load(&place).is_ok_and(|b| b == bytes) {
        return Ok(about);
    }
    // The game may look at any moment, so it never sees half a file.
    let next = folder.join(format!("{}.{}.new", about.id, std::process::id()));
    fs::write(&next, bytes).map_err(failed)?;
    if keep {
        for file in &old {
            shelve(file, &about.id, folder).map_err(failed)?;
        }
    }
    fs::rename(&next, &place).map_err(failed)?;
    for file in old.iter().filter(|f| **f != place) {
        fs::remove_file(file).map_err(failed)?;
    }
    Ok(about)
}
/// The files of a plugin in the player's own folder, whatever they are called.
fn files_of(id: &str, folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    all.map(|f| f.path())
        .filter(|f| {
            let same = |b: Vec<u8>| About::read(&b).is_ok_and(|a| a.id == id);
            f.extension().is_some_and(|e| e == "wasm") && load(f).is_ok_and(same)
        })
        .collect()
}
/// Delete a plugin from the player's own folder, with its earlier versions.
pub fn remove(id: &str, folder: &Path) -> Result<()> {
    let failed = |e: std::io::Error| format!("It could not be removed. {e}");
    for file in files_of(id, folder) {
        fs::remove_file(&file).map_err(failed)?;
    }
    if !name(id) {
        return Ok(());
    }
    match fs::remove_dir_all(folder.join(VERSIONS).join(id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed(e)),
        _ => Ok(()),
    }
}

/// Where earlier versions of the player's plugins are, in a folder for each.
const VERSIONS: &str = "versions";
/// How many earlier versions of a plugin are kept.
const KEPT: usize = 5;

/// An earlier version of a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// The name of its file, for `go_back`.
    pub file: String,
    pub version: String,
    pub when: Option<SystemTime>,
}
/// Earlier versions of a plugin, the newest first. Files that aren't one of
/// them are left out.
pub fn versions(id: &str, folder: &Path) -> Vec<Version> {
    let all = numbered(&folder.join(VERSIONS).join(id));
    let one = |(_, path): (u32, PathBuf)| {
        let about = About::read(&load(&path).ok()?).ok()?;
        (about.id == id).then(|| Version {
            file: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            version: about.version,
            when: fs::metadata(&path).and_then(|m| m.modified()).ok(),
        })
    };
    all.into_iter().rev().filter_map(one).collect()
}
/// Files called 1.wasm, 2.wasm and so on, in that order.
fn numbered(folder: &Path) -> Vec<(u32, PathBuf)> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let one = |path: PathBuf| {
        let number = path.file_name()?.to_str()?.strip_suffix(".wasm")?;
        Some((number.parse().ok()?, path))
    };
    let mut all: Vec<_> = all.filter_map(|f| one(f.path())).collect();
    all.sort();
    all
}
/// Copy a plugin's file to its earlier versions. The same version is kept once.
fn shelve(file: &Path, id: &str, folder: &Path) -> std::io::Result<()> {
    let shelf = folder.join(VERSIONS).join(id);
    fs::create_dir_all(&shelf)?;
    let mut all = numbered(&shelf);
    let bytes = fs::read(file)?;
    let next = all.last().map_or(1, |l| l.0 + 1);
    let mut same = Vec::new();
    all.retain(|(_, path)| {
        let twice = fs::read(path).is_ok_and(|b| b == bytes);
        same.extend(twice.then(|| path.clone()));
        !twice
    });
    fs::copy(file, shelf.join(format!("{next}.wasm")))?;
    let old = all.len().saturating_sub(KEPT - 1);
    for path in same.iter().chain(all[..old].iter().map(|a| &a.1)) {
        fs::remove_file(path)?;
    }
    Ok(())
}
/// Use an earlier version again. The one in use is kept in its place.
pub fn go_back(id: &str, file: &str, own: &[&About], folder: &Path) -> Result<About> {
    let known = versions(id, folder);
    let version = known.iter().find(|v| v.file == file);
    let version = version.ok_or("That version is no longer there.")?;
    let path = folder.join(VERSIONS).join(id).join(&version.file);
    let bytes = load(&path)?;
    let about = put(&bytes, own, folder, true)?;
    // Putting it back may have made room by removing this one already.
    let _ = fs::remove_file(path);
    Ok(about)
}
/// What tells that something in the player's own folder is different.
pub fn stamp(folder: &Path) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = all
        .filter(|f| f.path().extension().is_some_and(|e| e == "wasm"))
        .filter_map(|f| {
            let about = f.metadata().ok()?;
            Some((f.path(), about.modified().ok(), about.len()))
        })
        .collect();
    all.sort();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_is_only_there_in_the_versions_it_names() {
        let about = |more: &str| {
            let text = format!(r#"{{"id":"a","name":"A","note":"A test","group":"HUD"{more}}}"#);
            serde_json::from_str::<About>(&text).unwrap()
        };
        let old = about(r#","versions":["1.8.9"]"#);
        assert!(old.check().is_ok() && old.suits("1.8.9") && !old.suits("26.4.1"));
        assert!(GAMES.iter().all(|g| about("").suits(g)));
        assert!(about(r#","versions":["1.7"]"#).check().is_err());
        let setting = |version: &str| {
            about(&format!(
                r#","settings":[{{"id":"b","label":"B","kind":"toggle","default":false,"versions":["{version}"]}}]"#
            ))
        };
        let mut part = setting("1.8.9");
        assert!(part.check().is_ok() && setting("1.7").check().is_err());
        part.fit("26.4.1");
        assert!(part.settings[0].hidden);
        part.fit("1.8.9");
        assert!(!part.settings[0].hidden);
    }

    #[test]
    fn a_screen_has_to_fit_and_questions_say_what_is_new() {
        let about = |screen: &str| {
            let text = format!(
                r#"{{"id":"a","name":"A","note":"A test","group":"HUD","colors":"Red is bad.","sizes":["wide"],"settings":[
                {{"id":"open","label":"Key","kind":"key","default":22}},{{"id":"some","label":"Some","kind":"toggle","default":true}}],"screen":{screen}}}"#
            );
            serde_json::from_str::<About>(&text).unwrap()
        };
        let good = about(r#"{"width":400,"height":300,"icon":"clock","key":"open"}"#);
        assert!(good.check().is_ok() && good.opener().is_some());
        assert_eq!(
            good.brings(),
            "Lines on the HUD, a widget for the pause menu and a screen of its own"
        );
        for bad in [
            r#"{"width":4000,"height":300}"#,
            r#"{"width":400,"height":300,"icon":"skull"}"#,
            r#"{"width":400,"height":300,"key":"some"}"#,
        ] {
            assert!(about(bad).check().is_err(), "{bad}");
        }
        let mut dressed = good.clone();
        dressed.dress();
        assert_eq!(dressed.setting("look_colors").unwrap().note, "Red is bad.");
        let list = |all: &[&str]| all.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let first = asks(&list(&["fight"]), &[], None);
        assert_eq!(first[0].2, "Your own hits");
        assert_eq!(first[1].2, "Nothing in the game");
        let (now, was) = (list(&["fight", "player"]), list(&["fight"]));
        let more = asks(&now, &[], Some((&was, &[])));
        let kinds: Vec<_> = more.iter().map(|m| (m.0, &*m.2)).collect();
        assert_eq!(
            kinds,
            [
                ("new see", "Your position and condition"),
                ("see", "Your own hits")
            ]
        );
    }
    #[test]
    fn earlier_versions_are_kept_and_can_come_back() {
        let made = |version: &str| {
            let about = format!(
                r#"{{\22id\22:\22mine\22,\22name\22:\22Mine\22,\22note\22:\22A test\22,\22group\22:\22HUD\22,\22version\22:\22{version}\22}}"#
            );
            wat::parse_str(format!(
                r#"(module (memory (export "memory") 1 4) (@custom "kestrel" "{about}")
                  (func (export "kestrel_input_v2") (result i32) i32.const 0)
                  (func (export "kestrel_update_v2") (param i32) (result i64) i64.const 0))"#
            ))
            .unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let now = || folder_version(folder);
        let old = || {
            versions("mine", folder)
                .into_iter()
                .map(|v| v.version)
                .collect::<Vec<_>>()
        };
        put(&made("1.0.0"), &[], folder, true).unwrap();
        put(&made("1.0.0"), &[], folder, true).unwrap();
        assert!(old().is_empty(), "The same file again is no new version.");
        put(&made("1.1.0"), &[], folder, true).unwrap();
        assert!(put(b"nonsense", &[], folder, true).is_err());
        assert_eq!((now(), old()), ("1.1.0".into(), vec!["1.0.0".to_string()]));
        let first = versions("mine", folder)[0].file.clone();
        go_back("mine", &first, &[], folder).unwrap();
        assert_eq!((now(), old()), ("1.0.0".into(), vec!["1.1.0".to_string()]));
        assert!(go_back("mine", "../mine.wasm", &[], folder).is_err());
        // Whoever builds it over and over doesn't fill the shelf.
        put(&made("1.2.0"), &[], folder, false).unwrap();
        assert_eq!((now(), old().len()), ("1.2.0".into(), 1));
        for n in 0..9 {
            put(&made(&format!("2.{n}.0")), &[], folder, true).unwrap();
        }
        assert_eq!(old(), ["2.7.0", "2.6.0", "2.5.0", "2.4.0", "2.3.0"]);
        remove("mine", folder).unwrap();
        assert!(old().is_empty() && stamp(folder).is_empty());
    }
    fn folder_version(at: &Path) -> String {
        let (all, problems) = folder(&[at]);
        assert!(all.len() == 1 && problems.is_empty());
        all[0].0.version.clone()
    }
}
