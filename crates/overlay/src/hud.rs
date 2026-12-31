//! What shows over the game while playing. Its look comes from a theme's hud.kui.
use crate::{
    letters::FAMILY,
    menu::load,
    options::Result,
    style::{Hud as Style, readable},
};
use kestrel_interface::{Contract, Ui, Value, gpu::Renderer, theme, ui::Area};
use kestrel_plugins::{
    Row, Tint,
    live::{GOOD, WARN},
};
use std::{collections::BTreeMap, path::Path, rc::Rc};

pub const FILE: &str = "hud.kui";
pub(crate) const SCREEN: &str = "hud";
pub const CONTRACT: Contract = Contract {
    data: &[
        "fps", "keys", "place", "server", "calm", "plugins", "shown", "gui", "players", "message",
        "speed", "style", "messages", "game", "look", "media", "pad",
    ],
    actions: &[],
};

/// Movement keys, as a plugin decided to show them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    pub forward: bool,
    pub left: bool,
    pub back: bool,
    pub right: bool,
    pub jump: bool,
}

/// Values a HUD can show. `None` means no enabled plugin provides it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub fps: Option<u16>,
    pub keys: Option<Keys>,
    /// Block position of the player.
    pub place: [i32; 3],
    pub facing: &'static str,
    /// Address and delay in milliseconds, on a server.
    pub server: Option<(String, u32)>,
    pub calm: bool,
    /// What each plugin that is on shows, by its id.
    pub plugins: BTreeMap<String, Vec<Row>>,
    /// How the player set each of them, by its id. See `panel::options`.
    pub options: BTreeMap<String, Value>,
    /// Everyone on the server while the player holds the key for it.
    pub players: Value,
    /// What Kestrel says for a moment, such as which profile is in use now.
    pub message: String,
    /// How fast the game runs, if the player wants to see that.
    pub speed: Value,
    /// See `Options::style`.
    pub style: Value,
    /// How plugins look, with the usual look under "". See `Options::looks`.
    pub looks: BTreeMap<String, Value>,
    /// What the game's own HUD would show, as the add-on describes it.
    pub game: Value,
    /// The newest messages and how the player wants to see them.
    pub messages: Value,
    /// What plays in another app, while the player wants to see that.
    pub media: Value,
    /// What the controller's buttons do now, and its radial menu while that is open.
    pub pad: Value,
}

/// A picture that the game draws itself, where the theme leaves room for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub what: Picture,
    /// Its place in the window's pixels: left, top, width and height.
    pub at: [f32; 4],
    /// The part of the window it may cover.
    pub clip: [f32; 4],
    /// How far it is rotated around its middle, in degrees.
    pub turn: f32,
}
/// Everything a theme left room for and that the game draws.
pub(crate) fn pictures(ui: &Ui, dpi: f32) -> Vec<Drawn> {
    let place = |a: Area| [a.x, a.y, a.w, a.h].map(|n| n * dpi);
    let all = ui.seen().into_iter();
    all.filter_map(|(name, area, clip, turn)| {
        Some(Drawn {
            what: Picture::read(&name)?,
            at: place(area),
            clip: place(clip),
            turn,
        })
    })
    .collect()
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    /// `left` is how much use an item has left, from 0 to 1.
    Item {
        id: i32,
        kind: i32,
        left: f32,
    },
    Effect(i32),
    /// Items with their number.
    Stack {
        id: i32,
        kind: i32,
        count: i32,
    },
    /// A place for items in the open window, such as a chest.
    Slot(i32),
    /// One of the pictures the game offers together with a menu.
    Icon(i32),
    /// A player's face, by their place in the list.
    Head(i32),
    /// The player, or the animal whose window is open.
    Figure(i32),
    /// The part of a message below the pointer: which message and which part.
    Line(i32, i32),
    /// The window around the items. A click outside of it drops what is held.
    Window,
    /// A place in the hotbar, with what is in it.
    Hot(i32),
    /// The land from above: how many blocks across, and whether it turns with the player.
    Map(i32, i32),
    /// A creature by the game's number for its kind.
    Mob(i32),
    /// What a SkyBlock plugin draws itself, by its place in `kestrel_sky::DRAWN`.
    Sky(i32),
    /// Nothing to draw, but a click here is one on that place in the open window.
    Press(i32),
}
impl Picture {
    /// Its number and up to three more for the add-on.
    pub fn numbers(self) -> ([i32; 3], f32) {
        match self {
            Self::Item { id, kind, left } => ([0, id, kind], left),
            Self::Effect(id) => ([1, id, 0], 0.),
            Self::Slot(id) => ([2, id, 0], 0.),
            Self::Icon(id) => ([3, id, 0], 0.),
            Self::Head(id) => ([4, id, 0], 0.),
            Self::Figure(id) => ([5, id, 0], 0.),
            Self::Line(id, run) => ([6, id, run], 0.),
            Self::Window => ([7, 0, 0], 0.),
            Self::Stack { id, kind, count } => ([8, id, kind], count as f32),
            Self::Hot(id) => ([9, id, 0], 0.),
            Self::Map(across, turns) => ([10, across, turns], 0.),
            Self::Mob(id) => ([11, id, 0], 0.),
            Self::Sky(id) => ([12, id, 0], 0.),
            Self::Press(id) => ([13, id, 0], 0.),
        }
    }
    /// From the name that themes pass on as an element's `piece`.
    fn read(name: &str) -> Option<Self> {
        if name == "window" {
            return Some(Self::Window);
        }
        let mut words = name.split(' ');
        let (what, id) = (words.next()?, words.next()?.parse().ok()?);
        match what {
            "item" => Some(Self::Item {
                id,
                kind: words.next()?.parse().ok()?,
                left: words.next()?.parse().ok()?,
            }),
            "stack" => Some(Self::Stack {
                id,
                kind: words.next()?.parse().ok()?,
                count: words.next()?.parse().ok()?,
            }),
            "effect" => Some(Self::Effect(id)),
            "slot" => Some(Self::Slot(id)),
            "press" => Some(Self::Press(id)),
            "icon" => Some(Self::Icon(id)),
            "head" => Some(Self::Head(id)),
            "figure" => Some(Self::Figure(id)),
            "hot" => Some(Self::Hot(id)),
            "mob" => Some(Self::Mob(id)),
            "sky" => Some(Self::Sky(id)),
            "map" => Some(Self::Map(id, words.next()?.parse().ok()?)),
            _ => None,
        }
    }
}

/// The colors that plugins' lines get where they show.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    pub back: Value,
    pub good: Value,
    pub warn: Value,
    pub bad: Value,
    /// Everything has the usual color.
    pub plain: bool,
}
impl Paint {
    fn tinted(&self, tint: Tint) -> Value {
        let part = |n: i32, by: i32| (n >> by & 255) as f32 / 255.;
        match tint {
            Some(n) if n >= 0 && !self.plain => {
                let own = Value::Color([part(n, 16), part(n, 8), part(n, 0), 1.]);
                readable(&own, &self.back)
            }
            None => Value::Null,
            _ if self.plain => Value::Null,
            Some(GOOD) => self.good.clone(),
            Some(WARN) => self.warn.clone(),
            Some(_) => self.bad.clone(),
        }
    }
}
/// A plugin's rows as themes see them.
pub fn rows(all: &[Row], paint: &Paint) -> Value {
    all.iter().map(|r| row(r, paint)).collect()
}
/// A plugin's own screen. Lines of one kind that follow each other make a part, such
/// as a table. What comes before the first long part is in `top` and stays in place.
pub fn screen(all: &[Row], paint: &Paint) -> Value {
    let kind = |r: &Row| match r {
        Row::Text { .. } => "facts",
        Row::Item { .. } | Row::Effect { .. } | Row::Key { .. } | Row::Mark { .. } => "things",
        Row::Slot { .. } => "slots",
        Row::Cells { .. } => "table",
        Row::Check { .. } => "checks",
        Row::Button { .. } => "buttons",
        Row::Tab { .. } => "tabs",
        Row::Spot { .. } => "spots",
        Row::Bars(_) | Row::Chart(..) => "chart",
        Row::Field { .. } => "field",
        Row::Huge(_) => "huge",
        Row::Note(_) => "note",
        Row::Nothing(_) => "nothing",
    };
    let parts = all.chunk_by(|a, b| kind(a) == kind(b) && !matches!(kind(a), "chart" | "field"));
    let parts: Vec<_> = parts.map(|p| (kind(&p[0]), rows(p, paint))).collect();
    let stays = |p: &(&str, Value)| matches!(p.0, "tabs" | "huge" | "buttons" | "field");
    let first = parts.iter().take_while(|p| stays(p)).count();
    let list = |all: &[(&str, Value)]| {
        let one = |(kind, items): &(&str, Value)| {
            Value::map([("kind", (*kind).into()), ("items", items.clone())])
        };
        all.iter().map(one).collect::<Value>()
    };
    Value::map([
        ("top", list(&parts[..first])),
        ("rest", list(&parts[first..])),
    ])
}
fn bars(all: &[(f32, bool)]) -> Value {
    let bar = |(high, marked): &(f32, bool)| {
        Value::map([
            ("high", f64::from(*high).into()),
            ("marked", (*marked).into()),
        ])
    };
    all.iter().map(bar).collect()
}
/// The rows without the names and units that the player hid. Names that tell rows apart
/// stay: only the first row loses its own, unless that has none and heads the others.
fn trimmed(rows: &[Row], options: &Value) -> Vec<Row> {
    let hides = |id: &str| {
        let on = options.field(id);
        !matches!(on, Value::Null) && !on.truthy()
    };
    let (no_name, no_unit) = (hides("look_label"), hides("look_unit"));
    let headed = matches!(rows.first(), Some(Row::Text { label, .. }) if !label.is_empty());
    let mut rows = rows.to_vec();
    for (at, row) in rows.iter_mut().enumerate() {
        if let Row::Text { label, .. } = row
            && no_name
            && (at == 0 || !headed)
        {
            label.clear();
        }
        if let Row::Text { unit, .. } | Row::Item { unit, .. } = row
            && no_unit
        {
            unit.clear();
        }
    }
    rows
}
/// A number and its unit, joined and apart.
fn amount(value: &str, unit: &str) -> [(&'static str, Value); 4] {
    // 40% and 90° stand together, and 40 ms apart.
    let close = unit.is_empty() || unit.starts_with(['%', '°']) && unit.chars().count() == 1;
    let whole = format!("{value}{}{unit}", if close { "" } else { " " });
    [
        ("value", whole.as_str().into()),
        ("number", value.into()),
        ("unit", unit.into()),
        ("close", close.into()),
    ]
}
fn row(row: &Row, paint: &Paint) -> Value {
    let tinted = |tint: &Tint| paint.tinted(*tint);
    let words = |kind: &str, text: &str| Value::map([("kind", kind.into()), ("text", text.into())]);
    match row {
        Row::Text {
            label,
            value,
            unit,
            tint,
        } => {
            let head = [
                ("tint", tinted(tint)),
                ("kind", "text".into()),
                ("label", label.as_str().into()),
            ];
            Value::map(head.into_iter().chain(amount(value, unit)))
        }
        Row::Key { name, down, note } => Value::map([
            ("kind", "key".into()),
            ("note", note.as_str().into()),
            ("name", name.as_str().into()),
            ("on", (*down).into()),
        ]),
        Row::Item {
            id,
            kind,
            left,
            value,
            unit,
            tint,
        } => {
            let picture = format!("item {id} {kind} {left}");
            let head = [
                ("tint", tinted(tint)),
                ("kind", "item".into()),
                ("picture", picture.as_str().into()),
                ("left", f64::from(*left).into()),
            ];
            Value::map(head.into_iter().chain(amount(value, unit)))
        }
        Row::Effect {
            id,
            name,
            value,
            tint,
        } => Value::map([
            ("tint", tinted(tint)),
            ("kind", "effect".into()),
            ("picture", format!("effect {id}").as_str().into()),
            ("name", name.as_str().into()),
            ("value", value.as_str().into()),
        ]),
        Row::Slot { id, kind, count } => {
            let picture = if *id > 0 {
                format!("stack {id} {kind} {count}")
            } else {
                String::new()
            };
            Value::map([
                ("kind", "slot".into()),
                ("picture", picture.as_str().into()),
                ("count", f64::from(*count).into()),
            ])
        }
        Row::Mark { at, kind, name } => Value::map([
            ("kind", "mark".into()),
            ("at", f64::from(*at).into()),
            ("mark", kind.as_str().into()),
            ("name", name.as_str().into()),
        ]),
        Row::Button { name, main, ask } => {
            let ask = ask.as_ref().map(|(name, text)| {
                Value::map([
                    ("name", name.as_str().into()),
                    ("text", text.as_str().into()),
                ])
            });
            Value::map([
                ("kind", "button".into()),
                ("name", name.as_str().into()),
                ("main", (*main).into()),
                ("ask", ask.unwrap_or_default()),
            ])
        }
        Row::Bars(all) => Value::map([
            ("kind", "bars".into()),
            ("name", "".into()),
            ("bars", bars(all)),
        ]),
        Row::Chart(name, all) => Value::map([
            ("kind", "chart".into()),
            ("name", name.as_str().into()),
            ("bars", bars(all)),
        ]),
        Row::Tab { name, on } => Value::map([
            ("kind", "tab".into()),
            ("name", name.as_str().into()),
            ("on", (*on).into()),
        ]),
        Row::Spot { name, at, on } => Value::map([
            ("kind", "spot".into()),
            ("name", name.as_str().into()),
            ("x", f64::from(at[0]).into()),
            ("y", f64::from(at[1]).into()),
            ("on", (*on).into()),
        ]),
        Row::Cells { head, all, tint } => Value::map([
            ("kind", "line".into()),
            ("head", (*head).into()),
            ("tint", tinted(tint)),
            (
                "cells",
                all.iter().map(|c| Value::from(c.as_str())).collect(),
            ),
        ]),
        Row::Check { id, name, on } => Value::map([
            ("kind", "check".into()),
            ("id", id.to_string().as_str().into()),
            ("name", name.as_str().into()),
            ("on", (*on).into()),
        ]),
        Row::Field { hint, button } => Value::map([
            ("kind", "field".into()),
            ("hint", hint.as_str().into()),
            ("name", button.as_str().into()),
        ]),
        Row::Huge(text) => words("huge", text),
        Row::Note(text) => words("note", text),
        Row::Nothing(text) => words("nothing", text),
    }
}
/// `keys` tells whether a key is held and `has` whether the plugin shows it.
fn plugin(rows: &[Row], options: &Value, look: &Value) -> Value {
    let keys = |held: bool| {
        let keys = rows.iter().filter_map(|r| match r {
            Row::Key { name, down, .. } => Some((name.clone(), (*down || !held).into())),
            _ => None,
        });
        Value::Map(Rc::new(keys.collect()))
    };
    let notes = rows.iter().filter_map(|r| match r {
        Row::Key { name, note, .. } => Some((name.clone(), note.as_str().into())),
        _ => None,
    });
    let set = rows.iter().filter_map(|r| match r {
        Row::Text { label, value, .. } if !label.is_empty() => {
            let number = value.parse::<f64>().ok().filter(|n| n.is_finite());
            let value = number.map_or_else(|| value.as_str().into(), Value::from);
            Some((label.clone(), value))
        }
        _ => None,
    });
    let paint = Paint {
        back: look.field("solid"),
        good: look.field("good"),
        warn: look.field("warn"),
        bad: look.field("bad"),
        plain: *options.field("look_colors").text() == *"One color",
    };
    Value::map([
        ("on", (!rows.is_empty()).into()),
        ("set", Value::Map(Rc::new(set.collect()))),
        ("rows", self::rows(&trimmed(rows, options), &paint)),
        ("keys", keys(true)),
        ("has", keys(false)),
        ("notes", Value::Map(Rc::new(notes.collect()))),
        ("opt", with_look(options, look)),
        ("look", look.clone()),
    ])
}

/// Themes from before the HUD had its own looks read these from each plugin.
fn with_look(options: &Value, look: &Value) -> Value {
    let Value::Map(all) = options else {
        return options.clone();
    };
    let mut all = (**all).clone();
    let word = if all.get("look_label").is_some_and(|l| !l.truthy()) {
        "Hidden".into()
    } else {
        look.field("word")
    };
    for (id, value) in [
        ("look_back", look.field("alpha")),
        ("look_color", look.field("text")),
        (
            "look_shadow",
            (look.field("shadow").num() == Some(1.)).into(),
        ),
        ("look_word", word),
    ] {
        all.insert(id.into(), value);
    }
    Value::Map(Rc::new(all))
}
/// A look with the length of its pixels here. Letters made of pixels only grow in
/// whole ones, and others in small steps. `size` is a plugin's own scale.
fn sized(look: &Value, size: f64, gui: &Gui) -> Value {
    let Value::Map(all) = look else {
        return look.clone();
    };
    let p = f64::from(gui.scale.max(1.));
    let scale = look.field("scale").num().unwrap_or(1.) * size;
    let scale = (scale / 0.05).round().max(10.) * 0.05;
    let mut all = (**all).clone();
    let dots = p * scale;
    let letter = (1.5 * dots + 0.01).floor().max(1.) / p;
    let (mut u, mut grown) = (scale, scale);
    if look.field("game").truthy() {
        grown = letter;
    } else if look.field("whole").truthy() {
        // The larger of the two pixel fonts is one and a half times as high.
        let (small, large) = (dots.round().max(1.), (dots / 1.5).round().max(1.));
        u = small / p;
        grown = u;
        if (large * 1.5 - dots).abs() < (small - dots).abs() {
            u = large * 1.5 / p;
            all.insert("font".into(), "Jersey 15".into());
            grown = large * 27. / 18.667 / p;
        }
    }
    let word = look.field("word_size").num().unwrap_or(12.);
    let word = word
        * if look.field("game").truthy() {
            letter
        } else {
            u
        };
    all.insert("word_size".into(), word.into());
    let size = look.field("size").num().unwrap_or(12.) * grown;
    all.insert("size".into(), size.into());
    let scale = u;
    all.insert("u".into(), scale.into());
    all.insert("letter".into(), letter.into());
    // A box with one line in it, and the space to the next one.
    let tall = look.field("tall").num().unwrap_or(26.);
    all.insert("high".into(), ((tall + 2.) * scale).into());
    Value::Map(Rc::new(all))
}

/// How many of the window's pixels one of the HUD's takes, where one of the game's own
/// takes `unit`. Letters are as high as the game's, and a box is as high as a hotbar slot.
pub fn scale(unit: f32) -> f32 {
    (unit * 0.75).max(1.)
}

/// How many of a window's pixels one of the game's own takes, as it chooses by itself.
pub fn pixel(window: [u32; 2]) -> f32 {
    let [w, h] = window.map(|n| n as f32);
    (w / 320.).min(h / 240.).floor().max(1.)
}

/// How large the game draws its own HUD here, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gui {
    /// One of the game's own pixels.
    pub unit: f32,
    pub chat: [f32; 2],
    pub board: [f32; 2],
    /// How far down the scoreboard starts.
    pub board_top: f32,
    /// The size of the window in the game's pixels, which it rounds up.
    pub screen: [f32; 2],
    /// The same size exactly, in logical pixels.
    pub window: [f32; 2],
    /// How many of the window's pixels one of the HUD's takes. See `scale`.
    pub scale: f32,
}
impl Gui {
    fn data(&self) -> Value {
        if self.unit <= 0. {
            return Value::Null;
        }
        let n = |n: f32| Value::from(f64::from(n));
        let size = |s: [f32; 2]| Value::map([("w", n(s[0])), ("h", n(s[1]))]);
        let [w, h] = self.board;
        let board = Value::map([("w", n(w)), ("h", n(h)), ("top", n(self.board_top))]);
        Value::map([
            ("unit", n(self.unit)),
            ("w", n(self.screen[0])),
            ("h", n(self.screen[1])),
            // How far the game's middle and bottom are from the window's.
            (
                "right",
                n((self.screen[0] / 2.).floor() * self.unit - self.window[0] / 2.),
            ),
            ("down", n(self.screen[1] * self.unit - self.window[1])),
            ("chat", size(self.chat)),
            ("board", if w > 0. { board } else { Value::Null }),
        ])
    }
}

/// A part of the HUD that the game draws, where the theme puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    /// In logical pixels.
    pub at: [f32; 2],
    pub width: f32,
    pub shown: bool,
}

fn data(s: &Shown, gui: &Gui) -> BTreeMap<String, Value> {
    let keys = s.keys.unwrap_or_default();
    let [x, y, z] = s.place.map(|v| Value::from(f64::from(v)));
    let (address, ping) = s.server.clone().unwrap_or_default();
    let usual = kestrel_plugins::panel::options(None);
    let common = s.looks.get("").cloned();
    let common =
        common.unwrap_or_else(|| Style::default().looks(false).remove("").unwrap_or_default());
    let one = |id: &str, rows: &Vec<Row>| {
        let options = s.options.get(id).unwrap_or(&usual);
        let size = options.field("look_size").num().unwrap_or(1.);
        let mut look = sized(s.looks.get(id).unwrap_or(&common), size, gui);
        if *options.field("look_colors").text() == *"One color"
            && let Value::Map(all) = &mut look
        {
            let text = all.get("text").cloned().unwrap_or_default();
            let all = Rc::make_mut(all);
            for name in ["good", "warn", "bad"] {
                all.insert(name.into(), text.clone());
            }
        }
        plugin(rows, options, &look)
    };
    [
        (
            "fps",
            Value::map([
                ("on", s.fps.is_some().into()),
                ("value", f64::from(s.fps.unwrap_or(0)).into()),
            ]),
        ),
        (
            "keys",
            Value::map([
                ("on", s.keys.is_some().into()),
                ("forward", keys.forward.into()),
                ("left", keys.left.into()),
                ("back", keys.back.into()),
                ("right", keys.right.into()),
                ("jump", keys.jump.into()),
            ]),
        ),
        (
            "place",
            Value::map([("x", x), ("y", y), ("z", z), ("facing", s.facing.into())]),
        ),
        (
            "server",
            Value::map([
                ("on", s.server.is_some().into()),
                ("address", address.as_str().into()),
                ("ping", f64::from(ping).into()),
            ]),
        ),
        ("calm", s.calm.into()),
        ("style", s.style.clone()),
        ("look", sized(&common, 1., gui)),
        ("messages", s.messages.clone()),
        ("game", s.game.clone()),
        ("players", s.players.clone()),
        ("message", s.message.as_str().into()),
        ("speed", s.speed.clone()),
        ("media", s.media.clone()),
        ("pad", s.pad.clone()),
        ("gui", gui.data()),
        (
            "plugins",
            Value::Map(Rc::new(
                s.plugins
                    .iter()
                    .map(|(k, v)| (k.clone(), one(k, v)))
                    .collect(),
            )),
        ),
        (
            "shown",
            s.plugins.keys().map(|k| Value::from(k.as_str())).collect(),
        ),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

pub struct Hud {
    ui: Ui,
    renderer: Renderer,
    shown: Shown,
    gui: Gui,
    size: [f32; 2],
    stale: bool,
    pub problem: String,
}

impl Hud {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        output: wgpu::TextureFormat,
        folder: Option<&Path>,
    ) -> Result<Self> {
        let (look, problem) = load(folder, FILE, SCREEN, CONTRACT)?;
        let (shown, gui) = (Shown::default(), Gui::default());
        let first = data(&shown, &gui);
        let mut ui = Ui::new(Rc::new(look), SCREEN, first, &Default::default());
        ui.exact = true;
        Ok(Self {
            ui,
            renderer: Renderer::new(device, queue, output),
            shown,
            gui,
            size: [0.; 2],
            stale: true,
            problem,
        })
    }

    /// Bring it up to date. Returns whether it looks different from the last frame.
    pub fn update(&mut self, now: f64, size: [f32; 2], shown: Shown) -> bool {
        let moving = self.ui.moving();
        let changed = self.feed(shown) | (self.size != size);
        self.size = size;
        if changed || moving || self.stale {
            self.ui.update(now, size);
        }
        std::mem::take(&mut self.stale) || changed || moving
    }
    /// Take in new values without arranging anything yet.
    pub fn feed(&mut self, shown: Shown) -> bool {
        let changed = self.shown != shown;
        if changed {
            self.ui.calm = shown.calm;
            self.ui.set_data(data(&shown, &self.gui));
            self.shown = shown;
        }
        changed
    }
    /// Whether the theme shows the player list. Otherwise the game does.
    pub fn lists_players(&self) -> bool {
        self.ui.theme().uses("players")
    }
    /// Whether the theme draws the hotbar, health and everything else that the
    /// game has in its HUD. Otherwise the game does.
    pub fn draws_all(&self) -> bool {
        self.ui.theme().uses("game")
    }
    /// Whether it draws what lies over the whole window too: a worn pumpkin, a portal and sleep.
    pub fn covers(&self) -> bool {
        self.ui.theme().uses("overlays")
    }
    /// Take in one of the game's pictures, for themes that look like it.
    /// Without one, the resource pack no longer has it.
    pub fn picture(&mut self, name: &str, picture: Option<Rc<theme::Picture>>) {
        self.ui.offer_picture(name, picture);
        self.stale = true;
    }
    pub fn letters(&mut self, files: Vec<Vec<u8>>) {
        self.ui.set_font(FAMILY, files);
        self.stale = true;
    }
    /// Whether the theme shows the messages. Otherwise the game does.
    pub fn talks(&self) -> bool {
        self.ui.theme().uses("messages")
    }
    /// Say how large the game's own parts are.
    pub fn measure(&mut self, gui: Gui) {
        if self.gui != gui {
            self.gui = gui;
            self.ui.set_data(data(&self.shown, &gui));
            self.stale = true;
        }
    }
    /// How many of the window's pixels one of the HUD's takes in this window. Before the
    /// first world, that is what the game would choose by itself.
    pub fn scale(&self, window: [u32; 2]) -> f32 {
        if self.gui.scale > 0. {
            return self.gui.scale;
        }
        scale(pixel(window))
    }
    /// Where the theme puts the parts that the game draws.
    pub fn pieces(&self) -> Vec<Piece> {
        let all = self.ui.pieces().into_iter();
        all.map(|(name, area, _, shown)| Piece {
            name,
            at: [area.x, area.y],
            width: area.w,
            shown,
        })
        .collect()
    }
    pub fn look(&mut self) -> &mut Ui {
        &mut self.ui
    }
    /// The fonts that this computer has.
    pub fn fonts(&self) -> Vec<String> {
        self.ui.fonts()
    }
    /// What an editor works on.
    pub fn parts(&mut self) -> (&mut Ui, &mut Renderer) {
        self.stale = true;
        (&mut self.ui, &mut self.renderer)
    }
    /// Load the look again, from another folder or a changed file.
    pub fn reload(&mut self, folder: Option<&Path>) -> Result<()> {
        let (look, problem) = load(folder, FILE, SCREEN, CONTRACT)?;
        self.ui.change_theme(Rc::new(look));
        (self.problem, self.stale) = (problem, true);
        Ok(())
    }
    /// Items and effects for the game to draw over the HUD.
    pub fn pictures(&self, dpi: f32) -> Vec<Drawn> {
        pictures(&self.ui, dpi)
    }
    /// Whether something on it looks different depending on what is behind.
    pub fn needs_behind(&mut self, dpi: f32) -> bool {
        self.ui.needs_behind(dpi)
    }
    /// Without `behind`, the rest of `output` stays clear.
    pub fn draw(
        &mut self,
        dpi: f32,
        size: [u32; 2],
        behind: Option<&wgpu::TextureView>,
        output: &wgpu::TextureView,
    ) {
        self.renderer
            .draw_over(&mut self.ui, dpi, size, behind, output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hud_rests_until_something_changes() {
        let (theme, problem) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        assert!(problem.is_empty());
        let keys = |down| {
            let key = |name: &str, down| Row::Key {
                name: name.into(),
                down,
                note: String::new(),
            };
            vec![key("forward", down), key("jump", false)]
        };
        let text = Row::Text {
            label: "FPS".into(),
            value: "240".into(),
            unit: String::new(),
            tint: None,
        };
        let item = Row::Item {
            id: 310,
            kind: 0,
            left: 0.5,
            value: "181".into(),
            unit: String::new(),
            tint: None,
        };
        let mut shown = Shown {
            plugins: [
                ("fps", vec![text.clone()]),
                ("keystrokes", keys(false)),
                ("armor", vec![item]),
                ("someone_elses", vec![text]),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into(),
            ..Default::default()
        };
        let mut ui = Ui::new(
            Rc::new(theme),
            SCREEN,
            data(&shown, &Gui::default()),
            &Default::default(),
        );
        for i in 0..5 {
            ui.update(f64::from(i), [1280., 720.]);
        }
        assert!(!ui.moving());
        // Only the helmet has a picture, and a plugin the theme doesn't know still shows.
        let pieces = ui.pieces();
        assert_eq!(pieces.len(), 1);
        let helmet = Picture::Item {
            id: 310,
            kind: 0,
            left: 0.5,
        };
        assert_eq!(Picture::read(&pieces[0].0), Some(helmet));
        assert!(pieces[0].1.x > 1000. && pieces[0].1.w == 16.);
        assert_eq!(Picture::read("item 310"), None);
        shown.plugins.insert("keystrokes".into(), keys(true));
        ui.set_data(data(&shown, &Gui::default()));
        ui.update(5.01, [1280., 720.]);
        assert!(ui.moving(), "A pressed key lights up");
    }

    /// At 1440p the letters were once more than three times as high as the game's.
    #[test]
    fn letters_are_as_high_as_the_games() {
        for (whole, game, size, high) in [
            (true, false, 18.667, 10. / 18.667),
            (true, true, 8., 7. / 8.),
            (false, false, 14.5, 0.72),
        ] {
            let look = Value::map([
                ("size", size.into()),
                ("whole", whole.into()),
                ("game", game.into()),
            ]);
            for unit in 2..=8_u8 {
                let gui = Gui {
                    unit: 1.,
                    scale: scale(unit.into()),
                    ..Gui::default()
                };
                let look = sized(&look, 1., &gui);
                let pixels = look.field("size").num().unwrap() * f64::from(gui.scale);
                let large = &*look.field("font").text() == "Jersey 15";
                let high = pixels * if large { 15. / 27. } else { high };
                let part = high / (f64::from(unit) * 7.);
                assert!((0.9..1.2).contains(&part), "{size} at {unit}: {part}");
            }
        }
    }

    #[test]
    fn the_games_own_parts_show_in_both_looks() {
        let (theme, _) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        let theme = Rc::new(theme);
        let sign = |has: i32, kind: &str| serde_json::json!({"x": 0, "y": 0, "has": has, "kind": kind, "parts": [16, 52]});
        let signs = [sign(2, ""), sign(1, ""), sign(0, ""), sign(2, "extra")];
        let game = serde_json::json!({
            "hotbar": {"slot": 3},
            "health": {"value": 3, "extra": 2, "state": "", "blink": true, "down": 0, "icons": signs},
            "armor": {"value": 3, "icons": signs},
            "food": {"value": 3, "hungry": true, "icons": signs},
            "air": {"value": 0.4, "icons": signs},
            "experience": {"level": 7, "part": 0.6, "fill": 110, "wide": 6, "up": false},
        });
        let gui = Gui {
            unit: 3.,
            screen: [427., 240.],
            window: [1280., 720.],
            ..Gui::default()
        };
        let row = |label: &str, value: &str| Row::Text {
            label: label.into(),
            value: value.into(),
            unit: String::new(),
            tint: None,
        };
        let plugin = |icons| vec![row("size", "1"), row("number", "1"), row("icons", icons)];
        let hotbar = vec![row("size", "1"), row("keys", "0")];
        for (classic, icons) in [(false, "0"), (false, "1"), (true, "0")] {
            let mut shown = Shown {
                game: crate::menu::value(&game),
                style: Value::map([("classic", classic.into())]),
                ..Default::default()
            };
            shown.plugins = [
                ("hotbar", hotbar.clone()),
                ("health", plugin(icons)),
                ("hunger", plugin(icons)),
                ("experience", vec![row("size", "1"), row("level", "1")]),
                ("map", vec![row("on", "1")]),
                ("creatures", vec![row("Pig", "2")]),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into();
            let mut ui = Ui::new(
                theme.clone(),
                SCREEN,
                data(&shown, &gui),
                &Default::default(),
            );
            ui.update(0., [1280., 720.]);
            assert_eq!(ui.take_problem(), None);
            // Nine items in a row, each sixteen of the game's pixels.
            let pieces = ui.pieces();
            let hot: Vec<_> = pieces
                .iter()
                .filter_map(|(what, at, ..)| match Picture::read(what) {
                    Some(Picture::Hot(n)) => Some((n, at.w)),
                    _ => None,
                })
                .collect();
            assert_eq!(hot.len(), 9, "classic {classic}");
            assert!(pieces.iter().any(|p| p.0.starts_with("map ")));
            assert!(hot.iter().all(|h| h.1 == 48.));
        }
    }

    #[test]
    fn skyblock_has_its_own_layout_and_only_there() {
        let (theme, _) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        let theme = Rc::new(theme);
        let row = |label: &str, value: &str| Row::Text {
            label: label.into(),
            value: value.into(),
            unit: String::new(),
            tint: None,
        };
        let mark = |at: f32, kind: &str, name: &str| Row::Mark {
            at,
            kind: kind.into(),
            name: name.into(),
        };
        let words = |t: &str| serde_json::json!({"runs": [{"text": t, "color": "#ffffff"}], "wide": 60, "left": 1});
        let mut board = words("SKYBLOCK");
        board["rows"] = serde_json::json!([{"runs": words("Whole line")["runs"], "points": "1"}]);
        (board["full"], board["thin"]) = (80.into(), 60.into());
        let mut game = serde_json::json!({
            "hotbar": {"slot": 3}, "board": board, "action": words("Whole message"),
            "air": {"value": 0.4, "icons": []},
            "experience": {"level": 7, "part": 0.6, "fill": 110, "wide": 6, "up": false},
        });
        for sky in [false, true] {
            if sky {
                game["sky"] = serde_json::json!({"rest": "3/7 Secrets", "lines": [{"runs": words("Talk to Jerry")["runs"]}]});
            }
            let shown = Shown {
                game: crate::menu::value(&game),
                plugins: [
                    ("hotbar", vec![row("size", "1"), row("keys", "0")]),
                    ("titles", vec![row("size", "1")]),
                    (
                        "scoreboard",
                        vec![row("size", "1"), row("number", "1"), row("hide", "0")],
                    ),
                    (
                        "sky_hud",
                        vec![
                            mark(0.9, "health", "957 / 957"),
                            mark(0.1, "extra", "+60"),
                            mark(0.5, "mana", "281 / 562"),
                            row("Coins", "22,463,677"),
                            row("Place", "Village"),
                            row("Defense", "660"),
                            row("Date", "Autumn 21st"),
                            row("Time", "6:10pm"),
                            mark(0., "sun", ""),
                            mark(0.3, "skill", "Farming"),
                            mark(0., "gain", "+12.5"),
                            mark(0., "full", "Inventory full"),
                        ],
                    ),
                ]
                .map(|(k, v)| (k.to_string(), v))
                .into(),
                options: [(
                    "sky_hud".into(),
                    Value::map([("corner", true.into()), ("rest", true.into())]),
                )]
                .into(),
                ..Default::default()
            };
            let gui = Gui {
                unit: 3.,
                screen: [427., 240.],
                window: [1280., 720.],
                ..Gui::default()
            };
            let mut ui = Ui::new(
                theme.clone(),
                SCREEN,
                data(&shown, &gui),
                &Default::default(),
            );
            ui.update(0., [1280., 720.]);
            assert_eq!(ui.take_problem(), None);
            let text = ui.shown_text().join("|");
            for part in [
                "957 / 957",
                "+60",
                "281 / 562",
                "22,463,677",
                "Village",
                "660",
                "6:10pm",
                "Farming",
                "+12.5",
                "30%",
                "Inventory full",
                "6 s",
                "3/7 Secrets",
                "Talk to Jerry",
            ] {
                assert_eq!(text.contains(part), sky, "{part}: {text}");
            }
            for part in ["Whole line", "Whole message"] {
                assert_eq!(text.contains(part), !sky, "{part}: {text}");
            }
            let first = ui
                .pieces()
                .iter()
                .find(|p| p.0.starts_with("hot "))
                .unwrap()
                .1
                .x;
            assert_eq!(first > 640., sky, "{first}");
        }
    }

    #[test]
    fn names_and_units_hide_without_mixing_up_the_rows() {
        let row = |label: &str, value: &str, unit: &str| Row::Text {
            label: label.into(),
            value: value.into(),
            unit: unit.into(),
            tint: None,
        };
        let said = |rows: &[Row], name: bool, unit: bool| -> Vec<String> {
            let options = Value::map([("look_label", name.into()), ("look_unit", unit.into())]);
            let rows = super::rows(&trimmed(rows, &options), &Paint::default());
            let one =
                |r: &Value| format!("{}|{}", r.field("value").text(), r.field("label").text());
            rows.list().iter().map(one).collect()
        };
        let fps = [row("Frame rate", "240", "FPS"), row("1% low", "95", "FPS")];
        assert_eq!(said(&fps, false, true), ["240 FPS|", "95 FPS|1% low"]);
        assert_eq!(said(&fps, true, false), ["240|Frame rate", "95|1% low"]);
        let card = [
            row("", "Radeon", ""),
            row("Load", "43", "%"),
            row("Heat", "62", "°C"),
        ];
        assert_eq!(
            said(&card, true, true),
            ["Radeon|", "43%|Load", "62 °C|Heat"]
        );
        assert_eq!(said(&card, false, true), ["Radeon|", "43%|", "62 °C|"]);
        let pearl = [Row::Item {
            id: 368,
            kind: 0,
            left: 0.5,
            value: "8.0".into(),
            unit: "s".into(),
            tint: None,
        }];
        assert_eq!(said(&pearl, true, true), ["8.0 s|"]);
        assert_eq!(said(&pearl, true, false), ["8.0|"]);
    }

    /// The list of players once slid away from the middle when its scale changed.
    #[test]
    fn the_player_list_stays_in_the_middle_at_every_scale() {
        let (theme, _) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        let theme = Rc::new(theme);
        let one = serde_json::json!({"name": [{"text": "Robin", "color": "#ffffff", "bold": false}],
            "score": "", "ping": 40, "own": true, "away": false});
        let players = serde_json::json!({"all": [one], "count": 1, "above": [], "below": []});
        let off = ["0.5", "1", "2"].map(|size| {
            let row = |label: &str, value: &str| Row::Text {
                label: label.into(),
                value: value.into(),
                unit: String::new(),
                tint: None,
            };
            let shown = Shown {
                players: crate::menu::value(&players),
                plugins: [(
                    "tablist".into(),
                    vec![row("number", "0"), row("size", size)],
                )]
                .into(),
                options: [("tablist".into(), Value::map([("heads", true.into())]))].into(),
                ..Default::default()
            };
            let mut ui = Ui::new(
                theme.clone(),
                SCREEN,
                data(&shown, &Gui::default()),
                &Default::default(),
            );
            ui.update(0., [1280., 720.]);
            assert_eq!(ui.take_problem(), None);
            let pieces = ui.pieces();
            let head = pieces.iter().find(|p| p.0.starts_with("head ")).unwrap();
            (640. - head.1.x) / size.parse::<f32>().unwrap()
        });
        assert!(
            off.iter().all(|o| (o - off[1]).abs() < 1. && *o > 100.),
            "{off:?}"
        );
    }

    #[test]
    fn the_pvp_parts_show_what_the_plugins_send() {
        let (theme, _) = load(None, "hud.kui", SCREEN, CONTRACT).unwrap();
        let stack = Row::Slot {
            id: 1,
            kind: 0,
            count: 64,
        };
        let empty = Row::Slot {
            id: 0,
            kind: 0,
            count: 0,
        };
        let told = Row::Text {
            label: String::new(),
            value: "Your helmet is at 9%".into(),
            unit: String::new(),
            tint: None,
        };
        let mark = |at: f32, name: &str| Row::Mark {
            at,
            kind: "way".into(),
            name: name.into(),
        };
        let bars = (0..120).map(|i| (i as f32 / 120., i == 60)).collect();
        let mut shown = Shown {
            plugins: [
                ("inventory", vec![stack, empty]),
                ("notifications", vec![told]),
                ("compass", vec![mark(0.5, "N"), mark(0.9, "E")]),
                ("frame_graph", vec![Row::Bars(bars)]),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into(),
            ..Default::default()
        };
        shown.message = "Bed Wars is in use.".into();
        let map =
            |all: &[(&'static str, &str)]| Value::map(all.iter().map(|(k, v)| (*k, (*v).into())));
        shown.speed = Value::map([
            ("fps", "248".into()),
            ("ms", "4.03 ms".into()),
            (
                "rows",
                [map(&[("name", "Shadows"), ("time", "1.40 ms")])]
                    .into_iter()
                    .collect(),
            ),
            (
                "lowered",
                "Quality is lowered right now, 240 FPS wanted".into(),
            ),
        ]);
        let mut ui = Ui::new(
            Rc::new(theme),
            SCREEN,
            data(&shown, &Gui::default()),
            &Default::default(),
        );
        for i in 0..5 {
            ui.update(f64::from(i), [1280., 720.]);
        }
        let text = ui.shown_text();
        for part in [
            "Your helmet is at 9%",
            "N",
            "E",
            "Bed Wars is in use.",
            "248 FPS",
            "1.40 ms",
            "Quality is lowered right now, 240 FPS wanted",
        ] {
            assert!(text.iter().any(|t| *t == *part), "{part} in {text:?}");
        }
        let pieces = ui.pieces();
        assert_eq!(pieces.len(), 1);
        assert!(matches!(
            Picture::read(&pieces[0].0),
            Some(Picture::Stack { id: 1, .. })
        ));
    }
}
