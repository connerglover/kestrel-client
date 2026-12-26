//! Edits a theme by hand while it runs. The page being edited is the real
//! interface, and every change goes into its file as text.
//!
//! The host shows an [`Editor`] around a [`Ui`], passes on input and carries
//! out what [`Editor::take`] returns.
mod arrange;
mod canvas;
mod fields;
mod inside;
mod pictures;
pub mod source;
mod stage;

pub use source::Read;
pub use stage::Stage;

use canvas::Drag;
use kestrel_interface::{
    Contract, Theme, Ui, Value,
    syntax::{self, Thing},
    ui::{Area, Grab, Key, Layer, Pointer, Press},
};
use source::{Draft, Result, Splice, moved, sorted};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
    rc::Rc,
};

const LOOK: &str = include_str!("editor.kui");
const FONTS: [(&str, &[u8]); 3] = [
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
];
/// What says where something is, apart from what it is.
const PLACE: [&str; 9] = [
    "left", "right", "top", "bottom", "x", "y", "scale", "hidden", "margin",
];
const CONTRACT: Contract = Contract {
    data: &[
        "full",
        "windowed",
        "title",
        "tool",
        "trying",
        "panels",
        "zoom",
        "undo",
        "redo",
        "note",
        "marks",
        "rows",
        "rows_high",
        "states",
        "groups",
        "adds",
        "head",
        "bar",
        "paint",
        "colors",
        "page",
        "sized",
        "rulers",
        "frame",
        "refused",
        // Arranging whole elements, see `arrange.rs`.
        "elements",
        "one",
        "many",
        "side",
        "some",
        "beside",
        "menu",
        "copied",
        "offers",
        "hud",
        "fonts",
        "listening",
        // Changing the parts of one, see `inside.rs`.
        "within",
        "places",
    ],
    actions: &[
        ("enter", 1),
        ("side", 1),
        ("card", 1),
        ("turn", 1),
        ("go_x", 1),
        ("go_y", 1),
        ("spot", 2),
        // These are the host's. See `Out::Do`.
        ("option_press", 1),
        ("option_choose", 2),
        ("option_slide", 2),
        ("option_type", 2),
        ("option_reset", 1),
        ("key_listen", 1),
        ("plugin_set", 2),
        ("app_open", 1),
        ("hud_theme", 1),
        ("hud_make", 0),
        ("hud_rename", 1),
        ("hud_delete", 0),
        ("hud_colors", 2),
        ("hud_mix", 1),
        ("hud_font", 2),
        ("hud_plugin", 2),
        ("hud_same", 0),
        ("hud_share", 1),
        ("tool", 1),
        ("row", 1),
        ("fold", 1),
        ("eye", 1),
        ("lock", 1),
        ("size", 1),
        ("slide_to", 2),
        ("border_pick", 1),
        ("border_edge", 1),
        ("border_repeat", 1),
        ("put", 2),
        ("flip", 1),
        ("clear", 1),
        ("add", 1),
        ("scrub", 1),
        ("paint_open", 1),
        ("paint_spot", 2),
        ("paint_hue", 1),
        ("paint_see", 1),
        ("paint_name", 1),
        ("resize", 1),
        ("state", 2),
        ("act", 1),
    ],
};
const ROW: f32 = 26.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// What the host has to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// Keep this text as the file.
    Save(String),
    Copy(String),
    /// Send the clipboard's text to [`Editor::insert`].
    Paste,
    /// Let someone choose a picture for [`Editor::bring`].
    Picture,
    /// Carry out one of the host's own actions, such as `option_press`. The number is the
    /// version that its settings have afterwards.
    Do(u64, String, Vec<Value>),
    /// Edit the menus instead of the HUD, or the other way around.
    Other,
    /// Go back to how the host's settings were in this version.
    Back(u64),
    Close,
    Minimize,
    Maximize,
}

/// How the pointer should look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Plain,
    Press,
    Text,
    Cross,
    Move,
    Across,
    Down,
    Falling,
    Rising,
}

pub struct Setup<'a> {
    pub title: &'a str,
    /// The theme's file as it is now.
    pub text: &'a str,
    /// The file it started from, to put single things back.
    pub first: Option<&'a str>,
    pub read: Read,
    pub contract: Contract,
    /// Only move and resize whole parts, such as for a HUD.
    pub simple: bool,
    /// Runs in a window of its own. It shows buttons for it, since the page's
    /// can't be used, and can ask for a file.
    pub windowed: bool,
    /// Elements can show pictures of the game's resource pack.
    pub pack: bool,
    /// The theme's folder, where its pictures are.
    pub folder: PathBuf,
}

struct Paint {
    id: String,
    hue: f32,
    spot: [f32; 2],
    see: f32,
}

pub struct Editor {
    chrome: Ui,
    draft: Draft,
    first: Option<Draft>,
    title: String,
    simple: bool,
    windowed: bool,
    pack: bool,
    folder: PathBuf,
    border: Option<pictures::Border>,
    /// Why a picture can't be used.
    refused: String,
    /// How large the page is made, or empty for the window's size.
    sized: String,
    trying: bool,
    panels: bool,
    tool: String,
    window: [f32; 2],
    page: [f32; 2],
    base: f32,
    at: [f32; 2],
    zoom: f32,
    fit: bool,
    layers: Vec<Layer>,
    /// One key per selected position, to tell repeated elements apart.
    keys: Vec<Key>,
    /// Where each selected element's properties are written.
    sets: Vec<HashMap<&'static str, usize>>,
    open: HashSet<Key>,
    scroll: f32,
    /// Scroll the layers to the selection once.
    follow: bool,
    pointer: Option<[f32; 2]>,
    drag: Option<Drag>,
    clicked: (f64, [f32; 2]),
    guides: Vec<[f32; 4]>,
    drop: Option<canvas::Drop>,
    paint: Option<Paint>,
    note: (String, f64),
    /// Whether the note offers to undo what it tells about.
    offers: bool,
    /// How far down the bar is.
    bar: f32,
    /// Where the panel beside an element is, and how high it can be.
    beside: [f32; 3],
    facts: HashMap<&'static str, Value>,
    owned: (Option<Rc<Theme>>, Vec<arrange::Owned>),
    /// The list that shows when nothing is chosen.
    side: String,
    menu: Option<[f32; 2]>,
    /// The element whose parts are being changed.
    within: Option<String>,
    /// The plugin whose look was copied, and its element's name.
    copied: Option<(String, String)>,
    some: bool,
    alt: bool,
    /// How many versions the host's settings had.
    count: u64,
    /// The text that the host has.
    saved: Rc<str>,
    now: f64,
    out: Vec<Out>,
}

fn chrome() -> Result<Theme> {
    let read = |name: &str| {
        let font = FONTS.iter().find(|f| f.0 == name);
        font.map(|f| f.1.to_vec())
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    };
    Theme::from_source(LOOK, read, CONTRACT, None)
}

impl Editor {
    /// Start editing. `ui` keeps showing the page, with the editor's version of it.
    pub fn new(setup: Setup, ui: &mut Ui) -> Result<Self> {
        let draft = Draft::new(setup.text, setup.read, setup.contract, Some(ui.theme()))?;
        let first = setup.first.and_then(|text| {
            let none = Box::new(|_: &str| Err(io::ErrorKind::NotFound.into()));
            Draft::new(text, none, setup.contract, Some(ui.theme())).ok()
        });
        ui.watched = true;
        ui.calm = true;
        ui.reveal = setup.simple;
        ui.pointer_moved(None);
        let data = CONTRACT.data.iter().map(|d| (d.to_string(), Value::Null));
        Ok(Self {
            chrome: Ui::new(
                Rc::new(chrome()?),
                "editor",
                data.collect(),
                &Default::default(),
            ),
            draft,
            first,
            title: setup.title.into(),
            simple: setup.simple,
            windowed: setup.windowed,
            pack: setup.pack,
            folder: setup.folder,
            border: None,
            refused: String::new(),
            sized: String::new(),
            trying: false,
            panels: true,
            tool: "move".into(),
            window: [0.; 2],
            page: [1.; 2],
            base: 1.,
            at: [0.; 2],
            zoom: 1.,
            fit: true,
            layers: Vec::new(),
            keys: Vec::new(),
            sets: Vec::new(),
            open: HashSet::new(),
            scroll: 0.,
            follow: false,
            pointer: None,
            drag: None,
            clicked: (f64::MIN, [0.; 2]),
            guides: Vec::new(),
            drop: None,
            paint: None,
            note: Default::default(),
            offers: false,
            bar: 8.,
            beside: [8., 8., 400.],
            facts: HashMap::new(),
            owned: (None, Vec::new()),
            side: String::new(),
            menu: None,
            within: None,
            copied: None,
            some: false,
            alt: false,
            count: 0,
            saved: setup.text.into(),
            now: 0.,
            out: Vec::new(),
        })
    }
    /// Give the page back to its host.
    pub fn finish(&mut self, ui: &mut Ui) {
        self.settle();
        ui.watched = false;
        ui.reveal = false;
        ui.posed = None;
        ui.pretend.clear();
        ui.pointer_moved(None);
        ui.take_commands();
    }
    pub fn text(&self) -> &str {
        &self.draft.now.text
    }
    pub fn take(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }
    pub fn say(&mut self, note: impl Into<String>) {
        self.note = (note.into(), self.now + 6.);
        self.offers = false;
    }
    /// The file changed somewhere else.
    pub fn adopt(&mut self, text: &str) {
        if *text != *self.draft.now.text {
            match self.draft.replace(text) {
                Ok(()) => {
                    self.keys.clear();
                    self.saved = self.draft.now.text.clone();
                }
                Err(e) => self.say(format!(
                    "The file has a problem, so your last version still shows. {e}"
                )),
            }
        }
    }
    /// Whether another frame would look different.
    pub fn moving(&self) -> bool {
        self.chrome.moving() || self.follow || !self.note.0.is_empty()
    }

    // Changes

    /// Change the file's text and keep track of everything that moves in it.
    fn change(&mut self, splices: &[Splice]) -> Result<()> {
        self.draft.apply(splices)?;
        for layer in &mut self.layers {
            layer.at = moved(layer.at, splices);
        }
        for at in self.sets.iter_mut().flat_map(HashMap::values_mut) {
            *at = moved(*at, splices);
        }
        Ok(())
    }
    /// Do one whole change, which one undo takes back.
    fn once(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) {
        let inside = self.draft.going();
        self.draft.begin();
        if let Err(e) = f(self) {
            if !inside {
                self.give_up();
            }
            return self.say(e);
        }
        if !inside {
            self.keep();
        }
    }
    fn keep(&mut self) {
        if self.draft.end() {
            self.save();
        }
    }
    fn save(&mut self) {
        if *self.saved != *self.draft.now.text {
            self.saved = self.draft.now.text.clone();
            self.out.push(Out::Save(self.saved.to_string()));
        }
    }
    /// Take back a change that is still going on.
    fn give_up(&mut self) {
        let was = self.draft.now.outside;
        self.draft.give_up();
        self.follow_back(was);
    }
    fn follow_back(&mut self, was: u64) {
        let now = self.draft.now.outside;
        if now != was {
            self.out.push(Out::Back(now));
        }
    }
    /// Finish whatever is going on.
    fn settle(&mut self) {
        self.drag = None;
        self.drop = None;
        self.guides.clear();
        self.keep();
    }
    fn source(&self, pick: usize, prop: &str) -> Option<usize> {
        self.sets.get(pick)?.get(prop).copied()
    }

    // Selection

    fn picked(&self) -> Vec<usize> {
        let list = self.draft.now.picked.iter().zip(&self.keys);
        list.filter_map(|(at, key)| {
            let same = |l: &&Layer| l.at == *at;
            let own = self
                .layers
                .iter()
                .position(|l| l.key == *key && l.at == *at);
            own.or_else(|| {
                let first = self.layers.iter().filter(same).find(|l| l.shown);
                first.and_then(|f| self.layers.iter().position(|l| l.key == f.key))
            })
        })
        .collect()
    }
    /// Whether something selected must stay as it is, and say so.
    fn stays(&mut self) -> bool {
        let locked = self.picked().iter().any(|i| self.layers[*i].locked);
        if locked {
            self.say("This is locked. Unlock it to change it.");
        }
        locked
    }
    fn main(&self) -> Option<usize> {
        self.picked().last().copied()
    }
    fn select(&mut self, list: &[usize]) {
        self.keep();
        self.draft.now.picked = list.iter().map(|i| self.layers[*i].at).collect();
        self.keys = list.iter().map(|i| self.layers[*i].key).collect();
        self.sets.clear();
        self.paint = None;
        self.follow = true;
        for i in list {
            let mut at = self.layers[*i].parent;
            while let Some(p) = at {
                self.open.insert(self.layers[p].key);
                at = self.layers[p].parent;
            }
        }
    }
    /// Select what a change just made, once it has been drawn.
    fn select_at(&mut self, at: usize) {
        self.draft.now.picked = vec![at];
        self.keys = vec![0];
        self.sets.clear();
        self.paint = None;
        self.follow = true;
    }
    fn above(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.layers[i].parent, |p| self.layers[*p].parent)
    }
    fn below(&self, i: usize) -> std::vec::IntoIter<usize> {
        let all = 0..self.layers.len();
        let inside = all.filter(|l| self.layers[*l].parent == Some(i));
        inside.collect::<Vec<_>>().into_iter()
    }
    fn beside(&self, i: usize) -> Vec<usize> {
        let parent = self.layers[i].parent;
        (0..self.layers.len())
            .filter(|l| self.layers[*l].parent == parent)
            .collect()
    }
    /// The nearest element around a layer, past the parts it came through.
    fn holder(&self, i: usize) -> Option<usize> {
        self.above(i).find(|p| !self.layers[*p].part)
    }
    fn parent_value(&self, ui: &Ui, layer: &Layer, name: &str) -> Value {
        let mut at = layer.parent;
        while let Some(p) = at.filter(|p| self.layers[*p].part) {
            at = self.layers[p].parent;
        }
        at.map_or(Value::Null, |p| ui.layer_value(&self.layers[p], name))
    }

    /// The name of a layer and a note to tell it from others.
    fn name(&self, i: usize) -> (String, String) {
        let layer = &self.layers[i];
        if let Some(own) = self.owned_of(i).filter(|_| !layer.part) {
            return (self.title(own), String::new());
        }
        let doc = &self.draft.now;
        let short = |s: &str| s.chars().take(40).collect::<String>();
        if layer.part {
            let spot = doc.find(layer.at).map(|i| &doc.spots()[i].what);
            let name = match spot {
                Some(Thing::Part { name, .. }) => name.to_string(),
                _ => "Part".into(),
            };
            let inside = self.layers[i + 1..]
                .iter()
                .take_while(|l| l.depth > layer.depth);
            let words = inside.map(|l| &l.words).find(|w| !w.is_empty());
            return (name, words.map(|w| short(w)).unwrap_or_default());
        }
        let kind = match layer.kind {
            "row" => "Row",
            "column" => "Column",
            "text" => "Text",
            "icon" => "Icon",
            "image" => "Image",
            "input" => "Text field",
            _ => "Box",
        };
        match short(&layer.words) {
            w if w.is_empty() => (kind.into(), w),
            w if layer.kind == "text" => (w, String::new()),
            w => (w, kind.into()),
        }
    }

    // Commands

    fn work(&mut self, ui: &mut Ui) {
        for command in self.chrome.take_commands() {
            let text = |i: usize| command.args[i].text().to_string();
            let num = |i: usize| command.args[i].num().unwrap_or(0.) as f32;
            let changes = [
                "put", "flip", "clear", "add", "scrub", "slide_to", "resize", "go_x", "go_y",
                "spot",
            ];
            self.menu = None;
            if changes.contains(&&*command.name) && *command.name != *"scrub" {
                self.make_own(ui);
            }
            if changes.contains(&&*command.name) && self.stays() {
                continue;
            }
            match &*command.name {
                "enter" => match &*text(0) {
                    "hud" | "menus" => {
                        self.settle();
                        self.out.push(Out::Other);
                    }
                    name => self.go_in(Some(name.into())),
                },
                "side" => {
                    let to = text(0);
                    self.select(&[]);
                    self.side = if self.side == to { String::new() } else { to };
                }
                "card" => self.card(num(0) as usize, true),
                "turn" => self.card(num(0) as usize, false),
                "go_x" | "go_y" => self.go_to(ui, &*command.name == "go_x", &text(0)),
                "spot" => self.put_spot(ui, num(0) as usize, num(1) as usize),
                name @ ("key_listen" | "app_open") => {
                    let n = self.draft.now.outside;
                    self.out.push(Out::Do(n, name.into(), command.args));
                }
                name if name.starts_with("option_")
                    || name.starts_with("hud_")
                    || name == "plugin_set" =>
                {
                    self.ask(name, command.args);
                    if name == "hud_delete" {
                        self.tell("The theme is deleted.");
                    }
                }
                "tool" => {
                    self.tool = text(0);
                    self.trying = false;
                }
                "row" => {
                    let i = num(0) as usize;
                    if i < self.layers.len() && !matches!(self.drag, Some(Drag::Row { .. })) {
                        self.select(&[i]);
                        self.follow = false;
                    }
                }
                "fold" => {
                    if let Some(key) = self.layers.get(num(0) as usize).map(|l| l.key)
                        && !self.open.remove(&key)
                    {
                        self.open.insert(key);
                    }
                }
                "eye" => {
                    let i = num(0) as usize;
                    if i < self.layers.len() {
                        self.select(&[i]);
                        self.act(ui, "hide");
                    }
                }
                "lock" => {
                    let i = num(0) as usize;
                    if i < self.layers.len() {
                        self.select(&[i]);
                        self.lock(ui);
                    }
                }
                "size" => {
                    self.sized = text(0);
                    self.fit = true;
                }
                "slide_to" => {
                    self.draft.begin();
                    self.fresh(ui);
                    self.slide(ui, &text(0), num(1));
                }
                "border_pick" => self.show_border(&text(0)),
                "border_edge" => {
                    if let Some(border) = &mut self.border {
                        border.edge = (4. + 56. * num(0)).round();
                    }
                }
                "border_repeat" => {
                    if let Some(border) = &mut self.border {
                        border.repeat = command.args[0].truthy();
                    }
                }
                "put" => self.put(ui, &text(0), &text(1)),
                "flip" => self.flip(ui, &text(0)),
                "clear" => {
                    let id = text(0);
                    let whole = id.split('#').next().unwrap_or_default().to_string();
                    self.once(|e| e.write(&whole, ""));
                }
                "add" => {
                    let add = fields::ADDS.iter().find(|a| a.0 == text(0));
                    for (name, value) in add.map(|a| a.2).unwrap_or_default() {
                        self.draft.begin();
                        if let Err(e) = self.write(&format!("p:{name}"), value) {
                            self.say(e);
                        }
                    }
                    self.keep();
                }
                "scrub" if self.drag.is_none() => {
                    let id = text(0);
                    let fields = self.groups(ui).into_iter().flat_map(|g| g.1);
                    let field = fields.into_iter().find(|f| f.id == id);
                    if let (Some(at), Some(Ok(from))) =
                        (self.pointer, field.map(|f| f.text.parse::<f64>()))
                    {
                        self.drag = Some(Drag::Scrub {
                            id,
                            start: at,
                            from,
                        });
                    }
                }
                "paint_open" => self.open_paint(ui, &text(0)),
                "paint_spot" => self.repaint(|p| p.spot = [num(0), num(1)]),
                "paint_hue" => self.repaint(|p| p.hue = num(0)),
                "paint_see" => self.repaint(|p| p.see = num(0)),
                "paint_name" => {
                    if let Some(id) = self.paint.as_ref().map(|p| p.id.clone()) {
                        self.once(|e| e.write(&id, &text(0)));
                        self.set_paint(ui, &id);
                    }
                }
                "resize" => {
                    self.draft.begin();
                    self.scale_to(0.5 + 1.5 * num(0));
                }
                "state" => {
                    let value = command.args[1].clone();
                    if !ui.set_state(&text(0), value.clone()) {
                        ui.pretend.insert(text(0), value);
                    }
                }
                "act" => self.act(ui, &text(0)),
                _ => {}
            }
        }
        if self.drag.is_none() && !self.chrome.held() {
            self.keep();
        }
    }

    pub(crate) fn act(&mut self, ui: &mut Ui, name: &str) {
        let changes = [
            "delete",
            "cut",
            "group",
            "ungroup",
            "forward",
            "back",
            "hide",
            "reset",
            "spread",
            "spread_x",
            "spread_y",
            "bigger",
            "smaller",
            "own_delete",
        ];
        if changes.contains(&name) && self.stays() {
            return;
        }
        if changes.contains(&name) && !self.simple {
            self.make_own(ui);
        }
        if self.arrange_act(ui, name) {
            return;
        }
        match name {
            "undo" | "redo" => {
                self.settle();
                let was = self.draft.now.outside;
                self.note.0.clear();
                let done = if name == "undo" {
                    self.draft.undo()
                } else {
                    self.draft.redo()
                };
                if done {
                    self.sets.clear();
                    self.keys = vec![0; self.draft.now.picked.len()];
                    self.paint = None;
                    self.save();
                    self.follow_back(was);
                }
            }
            "done" => {
                self.settle();
                self.out.push(Out::Close);
            }
            "try" => {
                self.trying = !self.trying;
                ui.calm = !self.trying;
                if !self.trying {
                    ui.pointer_moved(None);
                }
                self.select(&[]);
            }
            "parts" => self.go_in(None),
            "outside" => self.go_out(ui),
            "part_back" => self.part_back(),
            "add_text" | "add_picture" | "add_box" => self.add_inside(ui, &name[4..]),
            "fit" => self.fit = true,
            "full" => self.zoom_to(self.base, None),
            "closer" => self.zoom_to(self.zoom * 1.25, None),
            "farther" => self.zoom_to(self.zoom / 1.25, None),
            "panels" => {
                self.panels = !self.panels;
            }
            "minimize" => self.out.push(Out::Minimize),
            "maximize" => self.out.push(Out::Maximize),
            "nothing" => self.select(&[]),
            "paint_done" => self.paint = None,
            "copy" | "cut" => {
                let doc = &self.draft.now;
                let list = doc.picked.iter().filter_map(|at| doc.find(*at));
                let text: Vec<_> = list.map(|i| doc.lift(i)).collect();
                if !text.is_empty() {
                    self.out.push(Out::Copy(text.join("\n")));
                    if name == "cut" {
                        self.delete();
                    }
                }
            }
            "paste" => self.out.push(Out::Paste),
            "delete" => self.delete(),
            "duplicate" => self.duplicate(),
            "group" => self.group(),
            "ungroup" => self.ungroup(),
            "forward" | "back" => self.reorder(name == "forward"),
            "hide" => self.toggle(ui, "hidden"),
            "lock" => self.lock(ui),
            "spread" => self.spread(ui, None),
            "spread_x" | "spread_y" => self.spread(ui, Some(name == "spread_x")),
            "border_open" => self.open_border(ui),
            "border_use" => self.use_border(),
            "border_file" => self.out.push(Out::Picture),
            "border_close" => self.border = None,
            "refused_ok" => self.refused.clear(),
            "reset" => {
                self.draft.begin();
                self.reset(false);
                self.sizes_back(false);
            }
            "reset_all" => self.reset(true),
            "part" => {
                let doc = &self.draft.now;
                let i = self.main();
                // Go to the first element that the part is made of.
                if let Some(i) =
                    i.filter(|i| self.layers[*i].part && doc.find(self.layers[*i].at).is_some())
                    && let Some(next) = self.below(i).next()
                {
                    self.select(&[next]);
                }
            }
            "parent" => {
                if let Some(p) = self.main().and_then(|i| self.layers[i].parent) {
                    self.select(&[p]);
                }
            }
            "child" => {
                if let Some(c) = self.main().and_then(|i| self.below(i).next()) {
                    self.select(&[c]);
                }
            }
            "next" | "previous" => {
                if let Some(i) = self.main() {
                    let list = self.beside(i);
                    let at = list.iter().position(|l| *l == i).unwrap_or(0);
                    let by = if name == "next" { 1 } else { list.len() - 1 };
                    self.select(&[list[(at + by) % list.len()]]);
                }
            }
            _ => {}
        }
    }

    fn spots(&self) -> Vec<usize> {
        let doc = &self.draft.now;
        let mut list: Vec<_> = doc.picked.iter().filter_map(|at| doc.find(*at)).collect();
        list.sort_unstable();
        list.dedup();
        list
    }
    fn delete(&mut self) {
        let list = self.spots();
        self.once(|e| {
            let doc = &e.draft.now;
            let mut cuts = Vec::<Splice>::new();
            for i in list {
                let cut = doc.cut(doc.spots()[doc.item(i)].all.clone());
                if cuts.last().is_none_or(|c| c.0.end <= cut.0.start) {
                    cuts.push(cut);
                }
            }
            e.change(&cuts)
        });
        self.select(&[]);
    }
    fn duplicate(&mut self) {
        let list = self.spots();
        self.once(|e| {
            let doc = &e.draft.now;
            let copy = |i: &usize| {
                let all = doc.spots()[doc.item(*i)].all.clone();
                let text = doc.lift(doc.item(*i));
                (all.end, doc.copy_after(*i, &text))
            };
            let copies: Vec<_> = list.iter().map(copy).collect();
            let Some((end, first)) = copies.first().cloned() else {
                return Ok(());
            };
            let lead = first.1.len() - first.1.trim_start().len();
            e.change(&copies.into_iter().map(|c| c.1).collect::<Vec<_>>())?;
            if e.draft.now.find(end + lead).is_some() {
                e.select_at(end + lead);
            }
            Ok(())
        });
    }
    fn group(&mut self) {
        let list = self.spots();
        let across = {
            let areas: Vec<_> = self.picked().iter().map(|i| self.layers[*i].area).collect();
            areas
                .windows(2)
                .all(|a| (a[1].x - a[0].x).abs() > (a[1].y - a[0].y).abs())
        };
        self.once(|e| {
            let wrap = e.draft.now.wrap(
                &list,
                if across && list.len() > 1 {
                    "row"
                } else {
                    "column"
                },
            )?;
            let at = wrap.0.start;
            e.change(&[wrap])?;
            e.select_at(at);
            Ok(())
        });
    }
    fn ungroup(&mut self) {
        let list = self.spots();
        self.once(|e| {
            let i = *list.last().ok_or("Choose something first.")?;
            let out = e.draft.now.unwrap(i)?;
            let at = out.0.start;
            e.change(&[out])?;
            e.select_at(at);
            Ok(())
        });
    }
    /// Move something one place earlier or later among its neighbors.
    fn reorder(&mut self, later: bool) {
        let Some(i) = self.spots().last().copied() else {
            return;
        };
        self.once(|e| {
            let doc = &e.draft.now;
            let own = doc.item(i);
            let Some(home) = doc.parent(own) else {
                return Ok(());
            };
            let shown = |k: &usize| {
                use Thing::{Each, Element, If, Part};
                matches!(
                    doc.spots()[*k].what,
                    Element { .. } | Part { .. } | If { .. } | Each { .. }
                )
            };
            let kids: Vec<_> = doc.kids(home).filter(shown).collect();
            let Some(place) = kids.iter().position(|k| *k == own) else {
                return Ok(());
            };
            let other = if later {
                place.checked_add(1)
            } else {
                place.checked_sub(1)
            };
            let Some(other) = other.and_then(|o| kids.get(o)) else {
                return Ok(());
            };
            // Swap the two pieces of text.
            let (a, b) = if later { (own, *other) } else { (*other, own) };
            let (one, two) = (doc.spots()[a].all.clone(), doc.spots()[b].all.clone());
            let texts = [doc.part_of(&one).to_string(), doc.part_of(&two).to_string()];
            let inside = doc.spots()[i].all.start - doc.spots()[own].all.start;
            let at = if later {
                two.start + texts[1].len() - texts[0].len().min(texts[1].len()) + inside
            } else {
                one.start + inside
            };
            let at = if later {
                two.end - texts[0].len() + inside
            } else {
                at
            };
            let [x, y] = texts;
            e.change(&[(one, y), (two, x)])?;
            if e.draft.now.find(at).is_some() {
                e.select_at(at);
            }
            Ok(())
        });
    }
    fn lock(&mut self, ui: &Ui) {
        let Some(i) = self.main() else { return };
        let around = self.layers[i].parent;
        if around.is_some_and(|p| self.layers[p].locked) {
            return self.say("What is around it is locked. Unlock that first.");
        }
        self.toggle(ui, "locked");
    }
    /// Turn a switch of the selected element on or off.
    fn toggle(&mut self, ui: &Ui, prop: &str) {
        let Some(i) = self.main() else { return };
        let target = if self.layers[i].part {
            self.below(i).next()
        } else {
            Some(i)
        };
        let Some(t) = target else { return };
        let on = ui.layer_value(&self.layers[t], prop).truthy();
        let at = self.layers[t].at;
        self.once(|e| {
            let doc = &e.draft.now;
            let i = doc.find(at).ok_or("This part can't be changed here.")?;
            let splice = if on {
                doc.unset(i, prop, None)
            } else {
                Some(doc.set(i, prop, None, "true"))
            };
            e.change(&splice.into_iter().collect::<Vec<_>>())
        });
    }
    /// Put positions back to where the theme had them at first.
    fn reset(&mut self, all: bool) {
        let Some(first) = self.first.as_ref().map(|f| f.now.clone()) else {
            return;
        };
        let named = |doc: &source::Doc, i: usize| {
            ["piece", "label"]
                .iter()
                .find_map(|p| Some(doc.part_of(&doc.value(doc.prop(i, p)?)).to_string()))
        };
        let list = if all {
            let doc = &self.draft.now;
            let element = |i: &usize| matches!(doc.spots()[*i].what, Thing::Element { .. });
            let free = |i: &usize| doc.prop(*i, "locked").is_none();
            (0..doc.spots().len())
                .filter(element)
                .filter(free)
                .filter(|i| named(doc, *i).is_some())
                .collect()
        } else {
            self.spots()
        };
        self.once(|e| {
            let doc = &e.draft.now;
            let mut splices = Vec::new();
            for i in list {
                let Some(name) = named(doc, i) else { continue };
                let old = (0..first.spots().len()).find(|o| {
                    matches!(first.spots()[*o].what, Thing::Element { .. })
                        && named(&first, *o).as_ref() == Some(&name)
                });
                let Some(old) = old else { continue };
                let mut fresh = String::new();
                for p in PLACE {
                    let value = first.prop(old, p).map(|v| first.part_of(&first.value(v)));
                    match (value, doc.prop(i, p)) {
                        (Some(v), Some(own)) => splices.push((doc.value(own), v.into())),
                        (Some(v), None) => fresh += &format!("  {p}: {v}"),
                        (None, Some(_)) => splices.extend(doc.unset(i, p, None)),
                        (None, None) => {}
                    }
                }
                if !fresh.is_empty()
                    && let Some(inner) = doc.inner(i)
                {
                    splices.push((inner.start..inner.start, format!(" {} ", fresh.trim())));
                }
            }
            e.change(&sorted(splices))
        });
    }

    fn put(&mut self, ui: &mut Ui, id: &str, text: &str) {
        let field = self
            .groups(ui)
            .into_iter()
            .flat_map(|g| g.1)
            .find(|f| f.id == id);
        let Some(field) = field.filter(|f| f.text != text) else {
            return;
        };
        if let Some(name) = id.strip_prefix("hold_") {
            return self.hold(name, text);
        }
        match id {
            "x" | "y" | "w" | "h" => {
                let old = field.text.parse::<f32>().unwrap_or(0.);
                let Ok(new) = text.trim().trim_end_matches("px").parse::<f32>() else {
                    let prop = if id == "w" { "p:width#0" } else { "p:height#0" };
                    if matches!(id, "w" | "h") {
                        return self.once(|e| e.write(prop, text.trim()));
                    }
                    return self.say("Use a number here.");
                };
                self.place(ui, id, new, new - old);
            }
            "from" => {
                let own = self.main().map(|i| fields::picture(ui, &self.layers[i]));
                let own = own.unwrap_or_default();
                let source = own.rsplit('/').next().unwrap_or_default();
                let name = source.split('.').next().unwrap_or_default();
                let value = match text {
                    "pack" => source::quote(&format!("gui/{name}")),
                    _ => String::new(),
                };
                self.once(|e| e.write("p:pack", &value));
            }
            "mode_w" | "mode_h" => self.size_mode(ui, id == "mode_w", text),
            "kind" => {
                let list = self.spots();
                self.once(|e| {
                    let doc = &e.draft.now;
                    let words = list.iter().filter_map(|i| match &doc.spots()[*i].what {
                        Thing::Element { kind, .. } => {
                            let start = doc.spots()[*i].all.start;
                            Some((start..start + kind.len(), text.to_string()))
                        }
                        _ => None,
                    });
                    e.change(&words.collect::<Vec<_>>())
                });
            }
            "click" => {
                let Some(i) = self.spots().last().copied() else {
                    return;
                };
                self.once(|e| {
                    let doc = &e.draft.now;
                    let on = doc.kids(i).find(|k| {
                        matches!(&doc.spots()[*k].what, Thing::On { event: "click", .. })
                    });
                    let splice = match on {
                        Some(k) if text.trim().is_empty() => doc.cut(doc.spots()[k].all.clone()),
                        Some(k) => match &doc.spots()[k].what {
                            Thing::On { inner, .. } => {
                                (inner.clone(), format!(" {} ", text.trim()))
                            }
                            _ => return Ok(()),
                        },
                        None => {
                            let first = doc.kids(i).find(|k| {
                                !matches!(
                                    doc.spots()[*k].what,
                                    Thing::Prop { .. } | Thing::Rule | Thing::Let { .. }
                                )
                            });
                            doc.insert(i, first, &format!("on click {{ {} }}", text.trim()))
                        }
                    };
                    e.change(&[splice])
                });
            }
            _ => {
                let empty =
                    text.trim().is_empty() && (field.kind != "text" || !id.starts_with("a:"));
                let value = if empty {
                    String::new()
                } else {
                    Self::written(field.kind, text)
                };
                if empty && !id.starts_with("p:") {
                    return self.say("This needs a value.");
                }
                self.once(|e| e.write(id, &value));
                if self.paint.as_ref().is_some_and(|p| p.id == id) {
                    self.set_paint(ui, id);
                }
            }
        }
    }
    fn flip(&mut self, ui: &mut Ui, id: &str) {
        if id == "free" {
            return self.free(ui);
        }
        let field = self
            .groups(ui)
            .into_iter()
            .flat_map(|g| g.1)
            .find(|f| f.id == id);
        if let Some(f) = field {
            let to = if f.on { "false" } else { "true" };
            self.once(|e| e.write(id, to));
        }
    }

    // Colors

    fn open_paint(&mut self, ui: &mut Ui, id: &str) {
        if self.paint.as_ref().is_some_and(|p| p.id == id) {
            self.paint = None;
        } else {
            self.set_paint(ui, id);
        }
    }
    fn set_paint(&mut self, ui: &mut Ui, id: &str) {
        let field = self
            .groups(ui)
            .into_iter()
            .flat_map(|g| g.1)
            .find(|f| f.id == id);
        let color = field.and_then(|f| f.color).unwrap_or([1., 1., 1., 0.14]);
        let (hue, spot) = canvas::to_spot(color);
        // Gray has no hue of its own, so keep the last one.
        let hue = match &self.paint {
            Some(p) if spot[0] == 0. => p.hue,
            _ => hue,
        };
        self.paint = Some(Paint {
            id: id.into(),
            hue,
            spot,
            see: color[3],
        });
    }
    fn repaint(&mut self, f: impl FnOnce(&mut Paint)) {
        let Some(paint) = &mut self.paint else { return };
        f(paint);
        let color = canvas::from_spot(paint.hue, paint.spot, paint.see);
        let id = paint.id.clone();
        self.draft.begin();
        if let Err(e) = self.write(&id, &fields::hex(color)) {
            self.say(e);
        }
    }

    // Input

    pub fn pointer_moved(&mut self, ui: &mut Ui, at: Option<[f32; 2]>) {
        self.pointer = at;
        self.chrome.pointer_moved(at);
        if self.trying {
            let inside = at.filter(|p| !self.over_panel(*p));
            ui.pointer_moved(inside.map(|p| self.to_page(p)));
        }
        if self.drag.is_some() {
            self.pull(ui);
        }
        self.work(ui);
    }
    pub fn pointer_down(&mut self, ui: &mut Ui, mods: Mods) -> Grab {
        let Some(at) = self.pointer else {
            return Grab::None;
        };
        let panel = self.over_panel(at);
        if !panel && self.menu.take().is_some() {
            return Grab::None;
        }
        let grab = self.chrome.pointer_down();
        self.work(ui);
        if panel {
            if let Some(i) = self.row_at(at) {
                self.drag = Some(Drag::Row {
                    layer: i.0,
                    start: at,
                    moving: false,
                });
            }
            return grab;
        }
        if self.trying {
            ui.pointer_down();
            return Grab::None;
        }
        self.paint = None;
        self.press_page(ui, at, mods);
        Grab::None
    }
    pub fn pointer_up(&mut self, ui: &mut Ui) {
        let row = matches!(self.drag, Some(Drag::Row { moving: true, .. }));
        if row {
            // A row that was moved isn't a click.
            self.chrome.pointer_moved(None);
        }
        self.chrome.pointer_up();
        self.chrome.pointer_moved(self.pointer);
        if self.trying {
            ui.pointer_up();
        }
        self.let_go(ui);
        self.work(ui);
        self.keep();
    }
    /// The middle button moves the canvas.
    pub fn grab_canvas(&mut self, down: bool) {
        self.drag = match (self.pointer, down) {
            (Some(start), true) if !self.simple => Some(Drag::Pan {
                start,
                from: self.at,
            }),
            _ => None,
        };
    }
    /// The right button shows what can be done with an element.
    pub fn open_menu(&mut self, ui: &mut Ui) {
        let Some(at) = self.pointer.filter(|p| self.simple && !self.over_panel(*p)) else {
            return;
        };
        self.settle();
        self.menu = None;
        let Some(i) = self.aim(ui, self.to_page(at), false) else {
            return self.select(&[]);
        };
        if !self.picked().contains(&i) {
            self.select(&[i]);
        }
        self.menu = Some(at);
    }
    pub fn wheel(&mut self, ui: &mut Ui, x: f32, y: f32, mods: Mods) {
        let Some(at) = self.pointer else { return };
        if self.row_at(at).is_some() {
            self.scroll += y;
        } else if self.over_panel(at) {
            self.chrome.wheel(x, y);
        } else if self.trying && !mods.ctrl {
            ui.wheel(x, y);
        } else if self.simple {
            // The page always fills the window here.
        } else if mods.ctrl {
            self.zoom_to(self.zoom * (-y * 0.0025).exp(), Some(at));
        } else {
            let by = if mods.shift { [y, x] } else { [x, y] };
            self.fit = false;
            self.at = [self.at[0] - by[0], self.at[1] - by[1]];
        }
    }
    /// Whether typed letters go into a text field.
    pub fn typing(&self, ui: &Ui) -> bool {
        self.chrome.typing() || (self.trying && ui.typing())
    }
    /// Typed or pasted text.
    pub fn insert(&mut self, ui: &mut Ui, text: &str) {
        if self.chrome.typing() {
            self.chrome.insert(text);
        } else if self.trying && ui.typing() {
            ui.insert(text);
        } else if !self.trying && !self.simple {
            self.paste(text);
        }
        self.work(ui);
    }
    /// A key by its lowercase name, such as "escape", "arrowup" or "v".
    /// Letters for a text field come through [`Editor::insert`] instead.
    pub fn key(&mut self, ui: &mut Ui, name: &str, mods: Mods, repeat: bool) {
        self.press_key(ui, name, mods, repeat);
        self.work(ui);
    }
    fn press_key(&mut self, ui: &mut Ui, name: &str, mods: Mods, repeat: bool) {
        let field = self.chrome.typing();
        if mods.ctrl && matches!(name, "z" | "y") {
            let redo = name == "y" || mods.shift;
            return self.act(ui, if redo { "redo" } else { "undo" });
        }
        if field || (self.trying && ui.typing()) {
            let to = if field { &mut self.chrome } else { &mut *ui };
            match name {
                "a" if mods.ctrl => to.press(Press::SelectAll),
                "c" | "x" if mods.ctrl => {
                    if let Some(text) = to.selected_text() {
                        if name == "x" {
                            to.insert("");
                        }
                        self.out.push(Out::Copy(text));
                    }
                }
                "v" if mods.ctrl => self.out.push(Out::Paste),
                "tab" if field => self.next_field(ui, mods.shift),
                "escape" if field => {
                    self.chrome.set_state("typing", "".into());
                }
                "arrowup" | "arrowdown" if field => {
                    let by = if mods.shift { 10. } else { 1. }
                        * if name == "arrowup" { 1. } else { -1. };
                    self.step_field(ui, by);
                }
                _ => {
                    if let Some(press) = press(name, mods.shift) {
                        to.press(press);
                    } else {
                        to.shortcut(name);
                    }
                }
            }
            return;
        }
        if self.trying {
            match (name, press(name, mods.shift)) {
                ("p", _) if mods.ctrl => self.act(ui, "try"),
                (_, Some(press)) => ui.press(press),
                _ => drop(ui.shortcut(&if mods.ctrl {
                    format!("ctrl+{name}")
                } else {
                    name.into()
                })),
            }
            return;
        }
        let far = if self.simple { 8. } else { 10. };
        let by = if mods.shift { far } else { 1. };
        match name {
            "arrowleft" => return self.nudge(ui, [-by, 0.]),
            "arrowright" => return self.nudge(ui, [by, 0.]),
            "arrowup" => return self.nudge(ui, [0., -by]),
            "arrowdown" => return self.nudge(ui, [0., by]),
            _ if repeat => return,
            "escape" => {
                if !self.refused.is_empty() {
                    self.refused.clear();
                } else if self.border.is_some() {
                    self.border = None;
                } else if self.menu.take().is_some() {
                } else if self.drag.is_some() {
                    self.drag = None;
                    self.drop = None;
                    self.guides.clear();
                    self.give_up();
                } else if self.paint.is_some() {
                    self.paint = None;
                } else if self.tool != "move" {
                    self.tool = "move".into();
                } else if self.simple && self.draft.now.picked.is_empty() {
                    if self.side.is_empty() {
                        self.act(ui, "done");
                    }
                    self.side.clear();
                } else if self.within.is_some() {
                    let own = self.main();
                    let inner = own.is_some() && own != self.scope();
                    self.act(ui, if inner { "parent" } else { "outside" });
                } else {
                    self.select(&[]);
                }
                return;
            }
            "tab" => return self.act(ui, if mods.shift { "previous" } else { "next" }),
            _ => {}
        }
        if self.simple {
            match name {
                "delete" | "backspace" => self.act(ui, "off"),
                "a" if mods.ctrl => self.act(ui, "select_all"),
                _ => {}
            }
            return;
        }
        let act = match (name, mods.ctrl, mods.shift) {
            ("delete" | "backspace", ..) => "delete",
            ("d", true, _) => "duplicate",
            ("g", true, false) => "group",
            ("g", true, true) => "ungroup",
            ("c", true, _) => "copy",
            ("x", true, _) => "cut",
            ("v", true, _) => "paste",
            ("p", true, _) => "try",
            ("h", true, true) => "hide",
            ("l", true, true) => "lock",
            ("\\", true, _) => "panels",
            ("enter", _, false) => "child",
            ("enter", _, true) => "parent",
            ("]", ..) => "forward",
            ("[", ..) => "back",
            ("1", false, true) => "fit",
            ("0", ..) => "full",
            ("=" | "+", ..) => "closer",
            ("-", ..) => "farther",
            _ => "",
        };
        if !act.is_empty() {
            return self.act(ui, act);
        }
        if !mods.ctrl && !mods.alt {
            let tool = match name {
                "v" => "move",
                "h" => "hand",
                "b" | "r" => "box",
                "a" => "row",
                "c" => "column",
                "t" => "text",
                "i" => "icon",
                _ => return,
            };
            self.tool = tool.into();
        }
    }
    fn next_field(&mut self, ui: &mut Ui, back: bool) {
        let id = self.chrome.state("typing").text();
        let typed = self.chrome.state("typed").text();
        self.put(ui, &id, &typed);
        let can = |f: &fields::Field| matches!(f.kind, "num" | "text" | "color" | "code");
        let fields: Vec<_> = self
            .groups(ui)
            .into_iter()
            .flat_map(|g| g.1)
            .filter(can)
            .collect();
        let Some(at) = fields.iter().position(|f| *f.id == *id) else {
            return;
        };
        let next = if back { at + fields.len() - 1 } else { at + 1 } % fields.len();
        self.type_in(&fields[next]);
    }
    fn type_in(&mut self, field: &fields::Field) {
        self.chrome.set_state("typed", field.text.as_str().into());
        self.chrome.set_state("typing", field.id.as_str().into());
    }
    fn step_field(&mut self, ui: &mut Ui, by: f64) {
        let id = self.chrome.state("typing").text();
        let typed = self.chrome.state("typed").text();
        if let Ok(n) = typed.trim().parse::<f64>() {
            let next = source::number(n + by);
            self.put(ui, &id, &next);
            self.chrome.set_state("typed", next.as_str().into());
        }
    }
    fn paste(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() || text.len() > 100_000 {
            return;
        }
        let into = self.main();
        self.once(|e| {
            let doc = &e.draft.now;
            let i = into.and_then(|i| doc.find(e.layers[i].at));
            let splice = match i {
                Some(i) => doc.copy_after(i, text),
                None => doc.insert(e.screen().ok_or("There is no screen here.")?, None, text),
            };
            let at = splice.0.start + splice.1.len() - splice.1.trim_start().len();
            e.change(&[splice])
                .map_err(|e| format!("That can't be pasted here. {e}"))?;
            if e.draft.now.find(at).is_some() {
                e.select_at(at);
            }
            Ok(())
        });
    }
    fn screen(&self) -> Option<usize> {
        self.draft
            .now
            .spots()
            .iter()
            .position(|s| matches!(s.what, Thing::Screen { .. }))
    }

    pub fn cursor(&self, ui: &Ui) -> Hand {
        let Some(at) = self.pointer else {
            return Hand::Plain;
        };
        let plain = |p: Pointer| match p {
            Pointer::Default => Hand::Plain,
            Pointer::Hand => Hand::Press,
            Pointer::Text => Hand::Text,
        };
        if self.drag.is_none() && self.over_panel(at) {
            return plain(self.chrome.cursor());
        }
        if self.trying {
            return plain(ui.cursor());
        }
        self.page_cursor(at)
    }

    // Showing it

    fn groups(&self, ui: &mut Ui) -> Vec<fields::Group> {
        match self.main() {
            Some(i) if self.layers[i].locked => Vec::new(),
            Some(i) => self.fields(ui, &self.layers[i].clone()),
            None if self.draft.now.picked.is_empty() => self.theme_fields(ui),
            None => Vec::new(),
        }
    }

    /// Bring everything up to date. `size` is the window and `page` the space
    /// the interface gets, both in logical pixels. `base` is the page's normal zoom.
    pub fn update(&mut self, ui: &mut Ui, now: f64, size: [f32; 2], page: [f32; 2], base: f32) {
        self.now = now;
        let page = match &*self.sized {
            _ if self.simple => page,
            "1920" => [1920. / base, 1080. / base],
            "2560" => [2560. / base, 1440. / base],
            "small" => self.draft.now.theme.window.least.map(|n| n as f32),
            _ => page,
        };
        if self.note.1 < now {
            self.note.0.clear();
        }
        if !Rc::ptr_eq(ui.theme(), &self.draft.now.theme) {
            ui.change_theme(self.draft.now.theme.clone());
        }
        let hovering = self.paint.as_ref().map(|p| &p.id).and_then(|id| {
            let fields = self.groups(ui).into_iter().flat_map(|g| g.1);
            let field = fields.into_iter().find(|f| f.id == *id)?;
            field.when.to_lowercase().starts_with("hover").then_some(())
        });
        let own = self.main().map(|i| self.layers[i].key);
        ui.posed = hovering.and(own);
        (self.window, self.page, self.base) = (size, page, base);
        ui.update(now, page);
        ui.take_problem();
        ui.take_commands();
        self.layers = ui.layers();
        self.own();
        let picked = self.picked();
        for (key, i) in self.keys.iter_mut().zip(&picked) {
            *key = self.layers[*i].key;
        }
        self.trace(ui);
        self.look();
        let data = self.data(ui);
        self.chrome.calm = false;
        self.chrome.set_data(data);
        self.chrome.update(now, size);
    }
    /// Find where the properties of what is chosen are written.
    fn trace(&mut self, ui: &Ui) {
        let list = self.picked();
        self.sets = list
            .iter()
            .map(|i| {
                let layer = &self.layers[*i];
                let all = syntax::PROPS.iter();
                all.filter_map(|p| Some((*p, ui.layer_source(layer, p)?)))
                    .collect()
            })
            .collect();
    }

    /// The rows of the layers panel: what can be seen of the tree.
    fn rows(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut closed: Option<usize> = None;
        for (i, l) in self.layers.iter().enumerate() {
            if !self.in_scope(i) {
                continue;
            }
            if closed.is_some_and(|d| l.depth > d) {
                continue;
            }
            closed = None;
            out.push(i);
            if !self.open.contains(&l.key) {
                closed = Some(l.depth);
            }
        }
        out
    }
    fn data(&mut self, ui: &mut Ui) -> BTreeMap<String, Value> {
        let picked = self.picked();
        let rows = self.rows();
        let list = self.panel("layers");
        let high = list.map_or(300., |a| a.h);
        if self.follow
            && let Some(at) = picked.last().and_then(|p| rows.iter().position(|r| r == p))
        {
            let y = at as f32 * ROW;
            self.scroll = self.scroll.clamp(y + 2. * ROW - high, y - ROW);
        }
        self.follow = false;
        self.scroll = self.scroll.min(rows.len() as f32 * ROW - high).max(0.);
        let from = (self.scroll / ROW) as usize;
        let outer = self.scope().map_or(0, |s| self.layers[s].depth);
        let count = (high / ROW) as usize + 2;
        let shown = rows
            .iter()
            .enumerate()
            .skip(from)
            .take(count)
            .map(|(n, i)| {
                let l = &self.layers[*i];
                let (name, note) = self.name(*i);
                let more = self.layers.get(i + 1).is_some_and(|n| n.depth > l.depth);
                Value::map([
                    ("id", l.key.to_string().as_str().into()),
                    ("i", (*i as f64).into()),
                    ("y", f64::from(n as f32 * ROW - self.scroll).into()),
                    ("in", f64::from((l.depth - outer).min(9) as u8).into()),
                    ("name", name.as_str().into()),
                    ("note", note.as_str().into()),
                    ("kind", l.kind.into()),
                    ("part", l.part.into()),
                    ("more", more.into()),
                    ("open", self.open.contains(&l.key).into()),
                    ("seen", l.shown.into()),
                    ("hidden", l.hidden.into()),
                    ("locked", l.locked.into()),
                    ("here", picked.contains(i).into()),
                ])
            });
        let shown: Value = shown.collect();

        let groups = if self.simple {
            Vec::new()
        } else {
            self.groups(ui)
        };
        let adds = match picked.last().map(|i| &self.layers[*i]) {
            Some(l) if !l.part && !l.locked && !matches!(l.kind, "text" | "icon") => {
                let new = fields::ADDS
                    .iter()
                    .filter(|a| ui.layer_source(l, a.0).is_none());
                new.map(|a| Value::map([("id", a.0.into()), ("name", a.1.into())]))
                    .collect()
            }
            _ => Value::Null,
        };
        let head = picked
            .last()
            .map_or(Value::Null, |i| self.head(ui, *i, picked.len()));
        let paint = self.paint.as_ref().map_or(Value::Null, |p| {
            let solid = canvas::from_spot(p.hue, p.spot, 1.);
            Value::map([
                ("id", p.id.as_str().into()),
                ("hue", f64::from(p.hue).into()),
                ("pure", Value::Color(canvas::from_spot(p.hue, [1., 0.], 1.))),
                ("x", f64::from(p.spot[0]).into()),
                ("y", f64::from(p.spot[1]).into()),
                ("see", f64::from(p.see).into()),
                ("solid", Value::Color(solid)),
                (
                    "text",
                    fields::hex(canvas::from_spot(p.hue, p.spot, p.see))
                        .as_str()
                        .into(),
                ),
            ])
        });
        let colors = self
            .draft
            .now
            .spots()
            .iter()
            .filter(|s| s.depth == 0)
            .filter_map(|s| {
                let Thing::Let { name, .. } = &s.what else {
                    return None;
                };
                let color = ui.named(name).color()?;
                Some(Value::map([
                    ("name", (&**name).into()),
                    ("color", Value::Color(color)),
                ]))
            });
        let colors: Value = colors.take(40).collect();
        let percent = format!("{}%", (self.zoom / self.base * 100.).round());
        [
            ("full", (!self.simple).into()),
            ("windowed", self.windowed.into()),
            ("title", self.title.as_str().into()),
            ("tool", self.tool.as_str().into()),
            ("trying", self.trying.into()),
            ("panels", (self.panels && !self.simple).into()),
            ("zoom", percent.as_str().into()),
            ("undo", self.draft.can_undo().into()),
            ("redo", self.draft.can_redo().into()),
            ("note", self.note.0.as_str().into()),
            ("marks", self.marks(ui, &picked)),
            ("rows", shown),
            ("rows_high", f64::from(rows.len() as f32 * ROW).into()),
            (
                "states",
                match self.within {
                    Some(_) => Value::List(Default::default()),
                    None => self.states(ui),
                },
            ),
            ("groups", fields::shown(&groups)),
            ("adds", adds),
            ("head", head),
            ("paint", paint),
            ("colors", colors),
            ("sized", self.sized.as_str().into()),
            ("rulers", self.rulers()),
            (
                "within",
                self.owned
                    .1
                    .iter()
                    .find(|o| Some(&o.name) == self.within.as_ref())
                    .map_or(Value::Null, |o| {
                        Value::map([("name", self.title(o).as_str().into())])
                    }),
            ),
            ("places", self.places()),
            ("frame", self.border_data()),
            ("refused", self.refused.as_str().into()),
            (
                "page",
                format!("{} by {}", self.page[0].round(), self.page[1].round())
                    .as_str()
                    .into(),
            ),
        ]
        .into_iter()
        .chain(self.arrange_data())
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }
    fn head(&self, ui: &Ui, i: usize, count: usize) -> Value {
        let doc = &self.draft.now;
        let l = &self.layers[i];
        let (name, note) = self.name(i);
        let twins = self
            .layers
            .iter()
            .filter(|o| o.at == l.at && o.shown)
            .count();
        let mut about = Vec::new();
        if count > 1 {
            about.push(format!("{count} selected. Changes go to all of them."));
        } else {
            if let Some(Thing::Part { name, .. }) = doc.find(l.at).map(|i| &doc.spots()[i].what) {
                about.push(match doc.uses(name) {
                    1 => "A part of this theme, used once.".into(),
                    n => format!("A part of this theme, used in {n} places."),
                });
            } else if let Some(p) = self.above(i).find(|p| self.layers[*p].part) {
                about.push(match &self.within {
                    Some(own) => format!("Changes only show in {own}."),
                    None => format!(
                        "Inside {}. Changes show everywhere it is used.",
                        self.name(p).0
                    ),
                });
            }
            if twins > 1 && !l.part {
                about.push(format!("Shown {twins} times from one line in the file."));
            }
        }
        let (top, area) = self
            .movable(i)
            .map_or((None, l.area), |t| (Some(t), self.layers[t].area));
        let scale = top.map_or(1., |t| {
            ui.layer_value(&self.layers[t], "scale").num().unwrap_or(1.)
        });
        Value::map([
            ("name", name.as_str().into()),
            ("note", note.as_str().into()),
            ("about", about.join(" ").as_str().into()),
            ("part", l.part.into()),
            (
                "back",
                (Some(i) == self.scope() && self.as_it_came().is_some()).into(),
            ),
            ("count", (count as f64).into()),
            ("locked", l.locked.into()),
            (
                "hidden",
                (l.hidden || top.is_some_and(|t| self.layers[t].hidden)).into(),
            ),
            ("x", f64::from(area.x.round()).to_string().as_str().into()),
            ("y", f64::from(area.y.round()).to_string().as_str().into()),
            (
                "scale",
                format!("{}%", (scale * 100.).round()).as_str().into(),
            ),
            ("at", ((scale - 0.5) / 1.5).clamp(0., 1.).into()),
        ])
    }
    /// Pages and other states of the interface that can be shown.
    fn states(&self, ui: &Ui) -> Value {
        let file = &self.draft.now.theme.file;
        let heard = syntax::heard(&self.draft.now.text).unwrap_or_default();
        let shown = |v: &Value| match v {
            Value::Bool(b) => if *b { "On" } else { "Off" }.to_string(),
            v if v.text().is_empty() => "First".into(),
            v => {
                let text = v.text().replace('_', " ");
                let mut letters = text.chars();
                let first = letters.next().map(|c| c.to_uppercase().to_string());
                first.unwrap_or_default() + letters.as_str()
            }
        };
        let mut list: Vec<(String, Value, Vec<Value>)> = Vec::new();
        for state in &file.states {
            let now = ui.state(&state.name);
            let mut values = match now {
                Value::Bool(_) => vec![false.into(), true.into()],
                Value::Text(_) => heard
                    .iter()
                    .find(|h| h.0 == state.name)
                    .map(|h| h.1.clone())
                    .unwrap_or_default(),
                _ => continue,
            };
            if values.len() < 2 {
                continue;
            }
            if !values.contains(&now) {
                values.push(now.clone());
            }
            list.push((state.name.to_string(), now, values));
        }
        for (name, values) in &heard {
            let known = |n: &str| {
                list.iter().any(|l| l.0 == n) || file.states.iter().any(|s| *s.name == *n)
            };
            let now = ui.lookup_data(name);
            if !known(name) && matches!(now, Value::Text(_)) && values.len() > 1 {
                let mut values = values.clone();
                if !values.contains(&now) {
                    values.push(now.clone());
                }
                list.push((name.clone().to_string(), now, values));
            }
        }
        // Pages first, then whatever has the most to choose from.
        list.sort_by_key(|l| (l.0 != "page", matches!(l.1, Value::Bool(_))));
        let list = list.into_iter().map(|(name, now, values)| {
            let label = shown(&name.as_str().into());
            Value::map([
                ("id", name.as_str().into()),
                ("name", label.as_str().into()),
                (
                    "values",
                    values
                        .iter()
                        .map(|v| {
                            Value::map([
                                ("value", v.clone()),
                                ("name", shown(v).as_str().into()),
                                ("here", (*v == now).into()),
                            ])
                        })
                        .collect(),
                ),
            ])
        });
        list.collect()
    }

    fn panel(&self, name: &str) -> Option<Area> {
        let all = self.chrome.pieces();
        all.into_iter().find(|p| p.0 == name && p.3).map(|p| p.1)
    }
    fn over_panel(&self, at: [f32; 2]) -> bool {
        self.chrome
            .pieces()
            .iter()
            .any(|p| p.0 != "layers" && p.3 && p.1.contains(at))
    }
}

fn press(name: &str, select: bool) -> Option<Press> {
    Some(match name {
        "tab" => Press::Tab { back: select },
        "arrowup" => Press::Up,
        "arrowdown" => Press::Down,
        "arrowleft" => Press::Left { select },
        "arrowright" => Press::Right { select },
        "home" => Press::Home { select },
        "end" => Press::End { select },
        "backspace" => Press::Backspace,
        "delete" => Press::Delete,
        "enter" => Press::Enter,
        "space" => Press::Space,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Contract = Contract {
        data: &["status", "plugins"],
        actions: &[("go", 0)],
    };
    const TEXT: &str = r##"theme { api: 1  name: "Test" }
state page = "home"
let accent = #3366ff
part Chip(name) { row { width: 80  height: 20  fill: accent  text { text: name } } }
screen main {
  if page == "home" { box { label: "Badge"  absolute: true  left: 40  top: 30  width: 100  height: 50  fill: hover ? #ffffff : accent } }
  if page == "other" { text { text: "Other" } }
  row {
    absolute: true  left: 300  top: 300  width: 400  height: 60  gap: 10  fill: #222222
    Chip("One")
    Chip("Two")
    box { width: 50  height: 50  fill: #ff0000 }
  }
}
"##;
    struct Walk {
        ui: Ui,
        editor: Editor,
        now: f64,
    }
    impl Walk {
        fn new(simple: bool) -> Self {
            Self::with(simple, std::env::temp_dir().join("kestrel-editor-none"))
        }
        fn with(simple: bool, folder: PathBuf) -> Self {
            Self::of(TEXT, simple, folder)
        }
        fn of(text: &str, simple: bool, folder: PathBuf) -> Self {
            let none = |_: &str| Err(io::ErrorKind::NotFound.into());
            let own = folder.clone();
            let theme = Theme::from_source(text, none, PAGE, None).unwrap();
            let mut ui = Ui::new(
                Rc::new(theme),
                "main",
                Default::default(),
                &Default::default(),
            );
            let setup = Setup {
                title: "Test",
                text,
                first: Some(text),
                read: Box::new(move |name| std::fs::read(own.join(name))),
                contract: PAGE,
                simple,
                windowed: false,
                pack: true,
                folder,
            };
            let editor = Editor::new(setup, &mut ui).unwrap();
            let mut w = Self {
                ui,
                editor,
                now: 0.,
            };
            w.wait();
            w.wait();
            w
        }
        fn wait(&mut self) {
            self.now += 1.;
            self.editor
                .update(&mut self.ui, self.now, [1300., 800.], [1000., 700.], 1.);
        }
        /// A place on the page, in the window.
        fn on(&self, x: f32, y: f32) -> [f32; 2] {
            let a = self.editor.page_area();
            [a.x + x * self.editor.zoom, a.y + y * self.editor.zoom]
        }
        fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
            let e = &mut self.editor;
            e.pointer_moved(&mut self.ui, Some(from));
            e.pointer_down(&mut self.ui, Mods::default());
            for n in 1..=4 {
                let t = n as f32 / 4.;
                let p = [0, 1].map(|i| from[i] + (to[i] - from[i]) * t);
                self.editor.pointer_moved(&mut self.ui, Some(p));
                self.wait();
            }
            self.editor.pointer_up(&mut self.ui);
            self.wait();
            self.wait();
        }
        fn click(&mut self, at: [f32; 2]) {
            self.drag(at, at);
        }
        fn press(&mut self, name: &str) {
            let list = self.editor.chrome.controls();
            let found = list.iter().find(|c| c.0 == name);
            let a = found
                .unwrap_or_else(|| {
                    panic!(
                        "No {name:?} in {:?}, showing {:?}",
                        list.iter().map(|c| &c.0).collect::<Vec<_>>(),
                        self.editor.chrome.shown_text()
                    )
                })
                .2;
            // Reach what is further down in a panel.
            let mut y = a.y + a.h / 2.;
            if y > 780. {
                self.editor.pointer_moved(&mut self.ui, Some([a.x, 700.]));
                self.editor
                    .wheel(&mut self.ui, 0., y - 600., Mods::default());
                self.wait();
                let list = self.editor.chrome.controls();
                let a = list.iter().find(|c| c.0 == name).unwrap().2;
                y = a.y + a.h / 2.;
            }
            self.click([a.x + a.w / 2., y]);
        }
        fn has(&self, text: &str) {
            assert!(
                self.editor.text().contains(text),
                "No {text:?} in {}",
                self.editor.text()
            );
        }
    }

    #[test]
    fn elements_can_be_selected_moved_and_resized() {
        let mut w = Walk::new(false);
        let (a, b) = (w.on(90., 55.), w.on(110., 95.));
        w.drag(a, b);
        w.has("left: 60  top: 70");
        assert!(
            matches!(&w.editor.take()[..], [Out::Save(_)]),
            "One drag saves once"
        );
        let (a, b) = (w.on(160., 120.), w.on(190., 140.));
        w.drag(a, b);
        w.has("width: 130  height: 70");
        w.editor.key(
            &mut w.ui,
            "z",
            Mods {
                ctrl: true,
                ..Default::default()
            },
            false,
        );
        w.wait();
        w.has("width: 100  height: 50");
        w.editor.key(
            &mut w.ui,
            "z",
            Mods {
                ctrl: true,
                ..Default::default()
            },
            false,
        );
        assert_eq!(w.editor.text(), TEXT);
    }

    #[test]
    fn a_row_puts_what_is_dragged_in_order() {
        let mut w = Walk::new(false);
        let at = w.on(505., 320.);
        w.click(w.on(690., 340.));
        w.click(at);
        let a = w.on(505., 320.);
        w.editor.act(&mut w.ui, "nothing");
        w.editor.pointer_moved(&mut w.ui, Some(a));
        w.editor.pointer_down(
            &mut w.ui,
            Mods {
                ctrl: true,
                ..Default::default()
            },
        );
        w.editor.pointer_up(&mut w.ui);
        w.wait();
        let to = w.on(310., 320.);
        w.drag(a, to);
        let t = w.editor.text();
        assert!(t.find("#ff0000") < t.find("Chip(\"One\")"), "{t}");
    }

    #[test]
    fn the_panels_work() {
        let mut w = Walk::new(false);
        w.press("Page, Other");
        assert!(w.ui.shown_text().contains(&"Other".into()));
        w.press("Page, Home");
        w.click(w.on(90., 55.));
        w.press("Corners, empty");
        w.editor.insert(&mut w.ui, "9");
        w.editor.key(&mut w.ui, "enter", Mods::default(), false);
        w.wait();
        w.has("radius: 9");
        w.editor.wheel(&mut w.ui, 0., -2000., Mods::default());
        w.wait();
        w.press("Duplicate");
        assert_eq!(w.editor.text().matches("Badge").count(), 2);
        w.press("Delete");
        assert_eq!(w.editor.text().matches("Badge").count(), 1);
    }

    #[test]
    fn locked_parts_stay_and_three_get_even_space() {
        let mut w = Walk::new(false);
        w.click(w.on(90., 55.));
        w.press("Lock");
        w.has("locked: true");
        // It can't be dragged, chosen on the page or removed.
        w.drag(w.on(90., 55.), w.on(200., 200.));
        w.has("left: 40  top: 30");
        assert!(w.editor.main().is_none());
        w.press("Layer Badge");
        w.editor.key(&mut w.ui, "delete", Mods::default(), false);
        w.has("Badge");
        w.press("Unlock");
        assert!(!w.editor.text().contains("locked"));

        w.editor.act(&mut w.ui, "nothing");
        let three = TEXT.replace(
            "  row {\n    absolute",
            "  box { absolute: true  left: 200  top: 40  width: 50  height: 20  fill: accent }\n  \
             box { absolute: true  left: 410  top: 90  width: 90  height: 20  fill: accent }\n  row {\n    absolute",
        );
        w.editor.adopt(&three);
        w.wait();
        for (x, y) in [(90., 55.), (210., 50.), (420., 100.)] {
            let shift = Mods {
                shift: true,
                ..Default::default()
            };
            let at = w.on(x, y);
            w.editor.pointer_moved(&mut w.ui, Some(at));
            w.editor.pointer_down(&mut w.ui, shift);
            w.editor.pointer_up(&mut w.ui);
            w.wait();
        }
        w.press("Space evenly");
        // From 40 to 500 with 240 of it used leaves 110 on each side.
        w.has("left: 250  top: 40");
        w.has("left: 40  top: 30");
        w.has("left: 410  top: 90");
        assert_eq!(w.editor.note.0, "The three parts are 110 apart.");
    }

    #[test]
    fn a_picture_becomes_a_border() {
        let base = std::env::temp_dir().join(format!("kestrel-border-{}", std::process::id()));
        std::fs::create_dir_all(base.join("theme")).unwrap();
        let picture = |name: &str, w| {
            let path = base.join(name);
            image::RgbaImage::new(w, 20).save(&path).unwrap();
            path
        };
        let mut w = Walk::with(false, base.join("theme"));
        w.editor.bring(&mut w.ui, &picture("Frame.png", 20));
        assert!(w.editor.note.0.starts_with("Choose the element"));
        w.click(w.on(90., 55.));
        w.editor.bring(&mut w.ui, &picture("large.png", 5000));
        w.wait();
        w.press("OK");
        assert!(w.editor.refused.is_empty() && w.editor.border.is_none());
        w.editor.bring(&mut w.ui, &base.join("Frame.png"));
        w.wait();
        w.press("Repeat");
        w.press("Use it");
        w.has("border_picture: \"frame.png\"  edge: 16  edges: \"repeat\"");
        assert_eq!(w.editor.take().len(), 1, "It saves once");
        // The pack's picture is asked for, and the theme's shows until it is there.
        w.press("Picture from Resource pack");
        w.has("pack: \"gui/frame\"");
        w.ui.paint(1.);
        assert!(w.ui.wanted.contains("gui/frame"));
        let words = w.editor.chrome.shown_text().join(" ");
        assert!(words.contains("no picture with this name"), "{words}");
        w.press("Picture from Theme");
        assert!(!w.editor.text().contains("pack:"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn effects_are_set_with_sliders_and_choices() {
        let mut w = Walk::new(false);
        w.click(w.on(90., 55.));
        w.press("Mask Circle");
        w.has("mask: \"circle\"");
        w.press("Blend Add");
        w.has("blend: \"add\"");
        w.press("Mask None");
        w.has("mask: none");
        let list = w.editor.chrome.controls();
        let slider = list.iter().find(|c| c.0 == "Rotation").unwrap().2;
        // Three quarters of the way is 90 degrees.
        let y = slider.y + slider.h / 2.;
        w.click([slider.x + slider.w * 0.75, y]);
        w.has("rotate: 90");
        assert_eq!(w.editor.take().len(), 4, "Each change saves once");
        // The badge is 100 by 50 around 90, 55. Now it stands upright.
        w.editor.act(&mut w.ui, "nothing");
        w.click(w.on(45., 55.));
        assert!(w.editor.main().is_none());
        w.click(w.on(90., 95.));
        assert!(w.editor.main().is_some());
        w.press("Size 2560");
        assert_eq!(w.editor.page, [2560., 1440.]);
        w.press("Size Small");
        assert_eq!(w.editor.page, [640., 440.]);
    }

    #[test]
    fn a_hud_part_keeps_to_the_nearest_edge() {
        let mut w = Walk::new(true);
        let (a, b) = (w.on(90., 55.), w.on(930., 640.));
        w.drag(a, b);
        assert!(!w.editor.text().contains("left: 40"));
        w.has("right: 20");
        w.has("bottom: 35");
        w.press("Scale and position, closed");
        w.press("Reset its place");
        w.has("left: 40");
        assert!(!w.editor.text().contains("bottom: 35"));
        // Hold the large row over the badge. The badge can still be reached.
        let (a, b) = (w.on(500., 330.), w.on(240., 60.));
        w.drag(a, b);
        w.click(w.on(90., 55.));
        let badge = w.editor.main().map(|i| w.editor.name(i).0);
        assert_eq!(badge.as_deref(), Some("Badge"));
    }

    /// Two readouts that share a part, and what a host says about their plugins.
    const HUD: &str = r##"theme { api: 1  name: "Test" }
part Plate(name) { row { height: 20  padding: [0, 8]  fill: #222222  Word(name) } }
part Word(name) { text { text: name  size: 12 } }
screen main {
  let speed = plugins.speed
  if plugins.fps.on { box { label: "FPS"  absolute: true  left: 8  top: 8  Plate("240") } }
  if speed.on { box { label: "Speed"  absolute: true  left: 8  top: 30  Plate("4.3") } }
  box { label: "Clock"  absolute: true  right: 8  bottom: 8  width: 60  height: 20  fill: #222222 }
}
"##;
    fn hud() -> Walk {
        let mut w = Walk::of(HUD, true, std::env::temp_dir().join("kestrel-editor-none"));
        w.tell(true);
        w.wait();
        w.wait();
        w
    }
    impl Walk {
        /// Say which plugins are on, like a host does.
        fn tell(&mut self, fps: bool) {
            let plugin = |id: &'static str, on: bool| {
                let size = Value::map([
                    ("id", format!("plugin.{id}.look_size").as_str().into()),
                    ("label", "Scale".into()),
                    ("kind", "slider".into()),
                    ("text", "1x".into()),
                    ("at", 0.2.into()),
                    ("step", 0.02.into()),
                ]);
                let word = Value::map([
                    ("id", format!("plugin.{id}.word").as_str().into()),
                    ("label", "Its word".into()),
                    ("kind", "toggle".into()),
                    ("on", true.into()),
                ]);
                Value::map([
                    ("id", id.into()),
                    ("group", "HUD".into()),
                    ("on", on.into()),
                    ("settings", [word, size].into_iter().collect()),
                ])
            };
            let list = [plugin("fps", fps), plugin("speed", true)];
            let on = |on: bool| Value::map([("on", on.into())]);
            let seen = Value::map([("fps", on(fps)), ("speed", on(true))]);
            self.ui.set_data([("plugins".to_string(), seen)].into());
            self.editor.fact("plugins", list.into_iter().collect());
        }
        fn asked(&mut self) -> Vec<Out> {
            self.editor.take()
        }
        fn hold(&mut self, name: &str, mods: Mods) {
            self.editor.key(&mut self.ui, name, mods, false);
            self.wait();
            self.wait();
        }
        fn sees(&self, text: &str) -> bool {
            self.editor
                .chrome
                .shown_text()
                .iter()
                .any(|t| t.contains(text))
        }
    }

    #[test]
    fn an_element_knows_its_plugin_through_a_name_for_the_condition() {
        let text = HUD.replace(
            "  if plugins.fps.on {",
            "  let shows = plugins.fps.on and not plugins.speed.off\n  if shows {",
        );
        let w = Walk::of(
            &text,
            true,
            std::env::temp_dir().join("kestrel-editor-none"),
        );
        assert_eq!(w.editor.owned.1[0].plugin, "fps");
    }
    #[test]
    fn an_element_has_its_plugins_settings_beside_it() {
        let mut w = hud();
        let of = |w: &Walk| {
            w.editor
                .owned
                .1
                .iter()
                .map(|o| o.plugin.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(of(&w), ["fps", "speed", ""]);
        assert!(w.sees("Drag to move"));
        w.click(w.on(14., 14.));
        w.press("Its word, on");
        let word = Value::from("plugin.fps.word");
        assert_eq!(w.asked(), [Out::Do(1, "option_press".into(), vec![word])]);
        w.press("Scale and position, closed");
        w.press("Larger");
        assert!(matches!(&w.asked()[..], [Out::Do(2, name, _)] if name == "option_slide"));
        // Places are typed as a distance from the nearest edge.
        w.press("From the top, 8");
        w.hold(
            "a",
            Mods {
                ctrl: true,
                ..Default::default()
            },
        );
        w.editor.insert(&mut w.ui, "90");
        w.hold("enter", Mods::default());
        w.has("left: 8  top: 90");
        w.press("Bottom right");
        w.has("right: 8  bottom: 30");
        w.press("FPS, on");
        assert!(w.sees("FPS is off."));
        let list = w.asked();
        assert!(
            matches!(list.last(), Some(Out::Do(3, name, _)) if name == "plugin_set"),
            "{list:?}"
        );
        w.tell(false);
        w.wait();
        // One undo after another, whether the file or the host's settings changed.
        w.editor.note.1 = f64::MAX;
        w.press("Undo this");
        assert_eq!(w.asked(), [Out::Back(2)]);
        w.tell(true);
        let ctrl = Mods {
            ctrl: true,
            ..Default::default()
        };
        w.hold("z", ctrl);
        assert!(matches!(&w.asked()[..], [Out::Save(_)]));
        w.hold("z", ctrl);
        w.hold("z", ctrl);
        assert_eq!(w.editor.text(), HUD);
        w.asked();
        w.hold("z", ctrl);
        assert_eq!(w.asked(), [Out::Back(0)]);
        w.hold("y", ctrl);
        assert_eq!(w.asked(), [Out::Back(1)]);
    }

    #[test]
    fn several_are_chosen_lined_up_and_kept_together() {
        let mut w = hud();
        w.drag(w.on(300., 200.), w.on(2., 2.));
        assert!(w.sees("2 chosen"));
        w.press("Keep together");
        assert_eq!(w.editor.text().matches("together: \"group 1\"").count(), 2);
        w.hold("escape", Mods::default());
        w.drag(w.on(14., 14.), w.on(214., 114.));
        w.has("left: 208  top: 108");
        w.has("left: 208  top: 130");
        w.press("Take apart");
        assert!(!w.editor.text().contains("together"));
        w.drag(w.on(214., 114.), w.on(314., 114.));
        w.has("left: 208  top: 130");
        w.hold(
            "a",
            Mods {
                ctrl: true,
                ..Default::default()
            },
        );
        assert!(w.sees("3 chosen"));
        w.press("Line up at the right");
        assert_eq!(
            w.editor.text().matches("right: 8").count(),
            3,
            "{}",
            w.editor.text()
        );
        w.press("Lock");
        assert_eq!(w.editor.text().matches("locked: true").count(), 3);
        w.hold("delete", Mods::default());
        assert!(w.sees("3 are off."), "{:?}", w.editor.note);
    }

    #[test]
    fn parts_of_one_element_change_without_the_others() {
        let mut w = hud();
        w.click(w.on(14., 14.));
        w.press("Edit its parts");
        assert!(w.editor.zoom > 2., "It fills the room: {}", w.editor.zoom);
        assert!(w.sees("FPS") && !w.sees("Clock"));
        // Straight to the number inside.
        let at = w.on(20., 18.);
        w.editor.pointer_moved(&mut w.ui, Some(at));
        w.editor.pointer_down(
            &mut w.ui,
            Mods {
                ctrl: true,
                ..Default::default()
            },
        );
        w.editor.pointer_up(&mut w.ui);
        w.wait();
        w.press("Size, 12");
        w.hold(
            "a",
            Mods {
                ctrl: true,
                ..Default::default()
            },
        );
        w.editor.insert(&mut w.ui, "20");
        w.hold("enter", Mods::default());
        w.has("part Word_own1(name) { text { text: name  size: 20 } }");
        w.has("part Word(name) { text { text: name  size: 12 } }");
        w.has("top: 8  Plate_own1(\"240\")");
        w.has("top: 30  Plate(\"4.3\")");
        for _ in 0..8 {
            if !w.editor.simple {
                w.hold("escape", Mods::default());
            }
        }
        assert!(w.editor.simple, "Escape leads back to the HUD");
        w.press("Edit its parts");
        w.press("Put it back as it came");
        assert_eq!(w.editor.text().replace("\n\n", "\n"), HUD);
        w.press("Add text");
        w.has("Plate(\"240\")  text { text: \"Text\" }");
        w.press("What to edit, FPS");
        w.press("Edit Menus");
        assert_eq!(w.asked().last(), Some(&Out::Other));
    }

    #[test]
    fn changing_the_parts_of_something_off_turns_it_on() {
        let mut w = hud();
        w.tell(false);
        w.wait();
        w.editor.go_in(Some("FPS".into()));
        let all = vec!["fps".into(), true.into()];
        assert_eq!(w.asked(), [Out::Do(1, "plugin_set".into(), all)]);
    }

    #[test]
    fn the_right_button_and_the_lists_work() {
        let mut w = hud();
        let at = w.on(14., 14.);
        w.editor.pointer_moved(&mut w.ui, Some(at));
        w.editor.open_menu(&mut w.ui);
        w.wait();
        w.press("Copy its look");
        let at = w.on(14., 40.);
        w.editor.pointer_moved(&mut w.ui, Some(at));
        w.editor.open_menu(&mut w.ui);
        w.wait();
        w.press("Paste a look");
        let all = ["fps", "speed"].map(Value::from).to_vec();
        assert_eq!(w.asked(), [Out::Do(1, "hud_copy".into(), all)]);
        w.hold("escape", Mods::default());
        w.press("Plugins");
        w.press("Settings of Clock");
        w.hold("delete", Mods::default());
        w.has("hidden: true");
        w.press("Plugins");
        w.press("Clock, off");
        assert!(!w.editor.text().contains("hidden"));
        w.press("New text");
        w.has("label: \"My text\"");
        w.press("Delete My text");
        assert!(!w.editor.text().contains("My text"));
    }
}
