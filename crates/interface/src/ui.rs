//! Turns a theme and host data into a laid out, animated and interactive tree.
//! The tree is rebuilt for each frame. Anything that lasts is kept by element key.
use crate::{
    syntax::{self, Action, Ease, Element, Expr, Item, Name, Timing},
    text::{Run, Shaped, Style as TextStyle, Texts},
    theme::{Picture, Theme},
    value::{self, Rgba, Value},
    words::Words,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    rc::Rc,
};
use taffy::prelude::{
    AvailableSpace, Dimension, FromLength, LengthPercentage, LengthPercentageAuto, NodeId, Rect,
    Size, TaffyTree,
};

const NODES: usize = 4000;
const DEPTH: usize = 64;
const TEXT_LIMIT: usize = 4096;
/// How far the pointer goes before what it carries changes places again.
const CARRY: f32 = 24.;

pub type Key = u64;
type Env = Vec<(Name, Value)>;
/// Goes before the name of a picture in the game's resource pack.
pub const PACK: &str = "pack ";
/// The parts an element came through, by where each is used and which use it is.
type Calls = Rc<Vec<(u32, Key)>>;

/// A request from the theme to the host program.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub name: Name,
    pub args: Vec<Value>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Area {
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn meets(&self, o: &Area) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    /// The smallest area around both.
    pub fn join(&self, o: &Area) -> Area {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Area {
            x,
            y,
            w: (self.x + self.w).max(o.x + o.w) - x,
            h: (self.y + self.h).max(o.y + o.h) - y,
        }
    }
    fn cut(&self, o: &Area) -> Area {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Area {
            x,
            y,
            w: (self.x + self.w).min(o.x + o.w).max(x) - x,
            h: (self.y + self.h).min(o.y + o.h).max(y) - y,
        }
    }
}

/// Where things show once what holds them is rotated: a cosine, a sine and a shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn(pub [f32; 4]);
impl Turn {
    pub const NONE: Self = Self([1., 0., 0., 0.]);

    /// Around the middle of an area, in degrees to the right.
    fn about(degrees: f32, a: &Area) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (x, y) = (a.x + a.w / 2., a.y + a.h / 2.);
        let turned = Self([cos, sin, 0., 0.]).of([x, y]);
        Self([cos, sin, x - turned[0], y - turned[1]])
    }
    /// Where a point shows.
    pub fn of(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [cos, sin, dx, dy] = self.0;
        [cos * x - sin * y + dx, sin * x + cos * y + dy]
    }
    /// The point that shows here.
    pub fn back(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [cos, sin, dx, dy] = self.0;
        let (x, y) = (x - dx, y - dy);
        [cos * x + sin * y, cos * y - sin * x]
    }
    fn with(&self, inner: &Self) -> Self {
        let ([a, b, ..], [c, d, x, y]) = (self.0, inner.0);
        let [x, y] = self.of([x, y]);
        Self([a * c - b * d, b * c + a * d, x, y])
    }
    pub fn degrees(&self) -> f32 {
        self.0[1].atan2(self.0[0]).to_degrees()
    }
    /// The same for a page that is moved and drawn at another size.
    pub fn placed(&self, scale: f32, [x, y]: [f32; 2]) -> Self {
        let [cos, sin, dx, dy] = self.0;
        let still = Self([cos, sin, 0., 0.]).of([x, y]);
        Self([
            cos,
            sin,
            dx * scale + x - still[0],
            dy * scale + y - still[1],
        ])
    }
    /// The area of the same size around where its middle shows.
    pub fn moved(&self, a: &Area) -> Area {
        if *self == Self::NONE {
            return *a;
        }
        let [x, y] = self.of([a.x + a.w / 2., a.y + a.h / 2.]);
        Area {
            x: x - a.w / 2.,
            y: y - a.h / 2.,
            ..*a
        }
    }
    /// The smallest upright area around a rotated one.
    pub fn around(&self, a: &Area) -> Area {
        if *self == Self::NONE {
            return *a;
        }
        let [cos, sin, ..] = self.0.map(f32::abs);
        let [x, y] = self.of([a.x + a.w / 2., a.y + a.h / 2.]);
        let (w, h) = (a.w * cos + a.h * sin, a.w * sin + a.h * cos);
        Area {
            x: x - w / 2.,
            y: y - h / 2.,
            w,
            h,
        }
    }
}

/// How colors join what is below them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Multiply,
}

/// Drawing instructions in physical pixels.
#[derive(Clone)]
pub enum Paint {
    Fill {
        a: Rgba,
        b: Rgba,
        angle: f32,
        border: f32,
        border_color: Rgba,
        /// How long each piece of a broken border is. 0 draws it whole.
        dash: f32,
    },
    Shadow {
        color: Rgba,
        blur: f32,
        /// Only around the area, brightest at its edge.
        glow: bool,
    },
    Glass {
        blur: f32,
        saturate: f32,
        /// Thickness, width of the round edge, highlight and color split.
        lens: Option<[f32; 4]>,
        a: Rgba,
        b: Rgba,
        angle: f32,
        border: f32,
        border_color: Rgba,
    },
    Picture {
        name: Name,
        picture: Rc<Picture>,
        uv: [f32; 4],
        /// Keep the edges of its pixels sharp.
        crisp: bool,
    },
    /// A picture whose corners keep their size.
    Border {
        name: Name,
        picture: Rc<Picture>,
        edge: f32,
        /// How much of the picture each edge takes, from 0 to 0.5.
        cut: [f32; 2],
        /// How often the middle repeats.
        tiles: [f32; 2],
        crisp: bool,
    },
    Text {
        shaped: Rc<Shaped>,
        color: Rgba,
        scale: f32,
        shade: Shade,
    },
    Icon {
        path: Name,
        view: [f32; 2],
        stroke: f32,
        color: Rgba,
    },
}
/// How text uses the colors of its runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shade {
    Own,
    /// All in the color of the text, such as for a shadow.
    Flat,
    /// Each color made darker, which is another kind of shadow.
    Darker(f32),
}
#[derive(Clone)]
pub struct Mark {
    pub area: Area,
    pub radius: f32,
    pub opacity: f32,
    pub clip: Area,
    pub clip_radius: f32,
    pub turn: Turn,
    pub clip_turn: Turn,
    pub blend: Blend,
    pub paint: Paint,
}

type Handlers = Vec<(&'static str, Rc<Vec<Action>>, Env)>;

/// One thing on screen as its author wrote it: an element or a used part.
#[derive(Clone, Debug)]
pub struct Layer {
    /// Where it starts in the theme's file.
    pub at: usize,
    pub key: Key,
    pub part: bool,
    pub kind: &'static str,
    /// The layer around it, as a place in the same list.
    pub parent: Option<usize>,
    pub depth: usize,
    pub area: Area,
    pub scale: f32,
    pub shown: bool,
    pub hidden: bool,
    /// An editor leaves it alone, and everything in it.
    pub locked: bool,
    pub turn: Turn,
    /// Its text, or its accessible name.
    pub words: String,
    node: usize,
}

struct Node {
    at: u32,
    calls: Calls,
    /// Where each property was set, while an editor is watching.
    sets: Vec<(&'static str, u32)>,
    key: Key,
    kind: &'static str,
    parent: Option<usize>,
    children: Vec<usize>,
    props: HashMap<&'static str, Value>,
    handlers: Handlers,
    bind: Option<Name>,
    text: Option<TextStyle>,
    look: Look,
    area: Area,
    clip: Area,
    turn: Turn,
    /// Of whatever cuts it off.
    clip_turn: Turn,
    blend: Blend,
    scale: f32,
    shown: bool,
    disabled: bool,
    /// It wasn't there before.
    fresh: bool,
    /// How far it has faded in by itself.
    fade: f32,
}

/// Values that pass from an element to everything inside it.
#[derive(Clone)]
struct Look {
    color: Rgba,
    size: f32,
    weight: f32,
    font: Name,
    ring: Rgba,
    /// Corners go in steps of this size. 0 makes them round.
    pixel: f32,
    /// How long things take to come, go and move, in milliseconds. 0 is at once.
    flow: f32,
}

impl Node {
    fn get(&self, prop: &str) -> &Value {
        self.props.get(prop).unwrap_or(&Value::Null)
    }
    fn num(&self, prop: &str, or: f32) -> f32 {
        self.get(prop)
            .num()
            .map_or(or, |n| if n.is_finite() { n as f32 } else { or })
    }
    fn yes(&self, prop: &str) -> bool {
        self.get(prop).truthy()
    }
    fn handles(&self, event: &str) -> bool {
        self.handlers.iter().any(|h| h.0 == event)
    }
    /// What it covers once its mask is applied.
    fn shape(&self) -> Area {
        let a = self.area;
        if &*self.get("mask").text() != "circle" {
            return a;
        }
        let side = a.w.min(a.h);
        Area {
            x: a.x + (a.w - side) / 2.,
            y: a.y + (a.h - side) / 2.,
            w: side,
            h: side,
        }
    }
    fn corners(&self) -> f32 {
        let own = self.num("radius", 0.) * self.scale;
        match &*self.get("mask").text() {
            "circle" => self.area.w.min(self.area.h) / 2.,
            "rounded" if own <= 0. => 12. * self.scale,
            _ => own,
        }
    }
    /// The corners on screen, as the shader takes them: a radius, or below
    /// zero `steps * 4096 + the size of one`.
    fn corner(&self, dpi: f32, most: f32) -> f32 {
        let round = (self.corners() * dpi).clamp(0., most.max(0.));
        if self.look.pixel <= 0. || round <= 0. || self.yes("mask") {
            return round;
        }
        let one = (self.look.pixel * self.scale * dpi).round().max(1.);
        -((round / one).round().clamp(1., 8.) * 4096. + one)
    }
    fn clips(&self) -> bool {
        self.yes("clip")
            || self.yes("scroll")
            || matches!(&*self.get("mask").text(), "circle" | "rounded")
    }
    fn holds(&self, at: [f32; 2]) -> bool {
        self.area.contains(self.turn.back(at)) && self.clip.contains(self.clip_turn.back(at))
    }
    /// Boxes that only arrange other elements let the pointer through.
    fn solid(&self) -> bool {
        let filled = self.get("fill").color().is_some_and(|c| c[3] > 0.);
        self.shown
            && (!matches!(self.kind, "box" | "row" | "column")
                || filled
                || !self.handlers.is_empty()
                || ["glass", "drag", "scroll", "modal", "border_picture"]
                    .iter()
                    .any(|p| self.yes(p)))
    }
    fn focusable(&self) -> bool {
        self.shown
            && !self.disabled
            && (self.kind == "input" || ["click", "slide", "carry"].iter().any(|e| self.handles(e)))
    }
}

#[derive(Clone)]
struct Motion {
    from: Value,
    to: Value,
    start: f64,
    timing: Timing,
}
impl Motion {
    fn at(&self, now: f64) -> (Value, bool) {
        let t = if self.timing.ms <= 0. {
            1.
        } else {
            ((now - self.start) * 1000. / self.timing.ms).clamp(0., 1.)
        };
        if t >= 1. {
            return (self.to.clone(), true);
        }
        let e = match self.timing.ease {
            Ease::Linear => t,
            Ease::Smooth => t * t * (3. - 2. * t),
            Ease::Out => 1. - (1. - t).powi(4),
            Ease::Spring => 1. - (-7.5 * t).exp() * ((7.5 * t).cos() + (7.5 * t).sin()),
        };
        let value = match (&self.from, &self.to) {
            (Value::Num(a), Value::Num(b)) => Value::Num(a + (b - a) * e),
            (Value::Percent(a), Value::Percent(b)) => Value::Percent(a + (b - a) * e),
            (Value::Color(a), Value::Color(b)) => {
                Value::Color(value::mix(*a, *b, e as f32).map(|c| c.clamp(0., 1.)))
            }
            _ => self.to.clone(),
        };
        (value, false)
    }
}
fn blends(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::Num(_), Value::Num(_))
            | (Value::Percent(_), Value::Percent(_))
            | (Value::Color(_), Value::Color(_))
    )
}

#[derive(Default)]
struct Keep {
    motions: HashMap<&'static str, Motion>,
    scroll: f32,
    /// How far it could scroll last.
    most: f32,
    /// What the bound state said last, to notice when someone sets it.
    told: f64,
    frame: u64,
    /// When it came, if it fades in by itself.
    born: Option<f64>,
    place: Option<Place>,
}

/// Where an element is in its parent, on the way there from where it was.
#[derive(Clone, Copy)]
struct Place {
    from: [f32; 4],
    to: [f32; 4],
    start: f64,
}
impl Place {
    fn still(to: [f32; 4]) -> Self {
        let (from, start) = (to, f64::MIN);
        Self { from, to, start }
    }
    /// The place at a time, and whether it still moves.
    fn at(&self, now: f64, ms: f32) -> ([f32; 4], bool) {
        let t = part(now, self.start, ms);
        if t >= 1. {
            return (self.to, false);
        }
        let e = 1. - (1. - t).powi(3);
        let one = |i: usize| self.from[i] + (self.to[i] - self.from[i]) * e;
        (std::array::from_fn(one), true)
    }
}
/// How much of a time has passed, from 0 to 1.
fn part(now: f64, start: f64, ms: f32) -> f32 {
    (((now - start) * 1000. / f64::from(ms.max(0.001))) as f32).clamp(0., 1.)
}

/// Something that went away and still fades. It can't be touched.
struct Ghost {
    nodes: Vec<Node>,
    /// What it was in, where that was, and how many elements came before it there.
    parent: Key,
    at: [f32; 2],
    slot: usize,
    start: f64,
}
impl Ghost {
    fn left(&self, now: f64) -> f32 {
        1. - part(now, self.start, self.nodes[0].look.flow * 0.4)
    }
    /// Follow what it was in, and stay inside `limit`.
    fn follow(&mut self, [x, y]: [f32; 2], limit: Area) {
        let by = [x - self.at[0], y - self.at[1]];
        self.at = [x, y];
        for node in &mut self.nodes {
            for area in [&mut node.area, &mut node.clip] {
                area.x += by[0];
                area.y += by[1];
            }
            node.clip = node.clip.cut(&limit);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Tab { back: bool },
    Up,
    Down,
    Left { select: bool },
    Right { select: bool },
    Home { select: bool },
    End { select: bool },
    Enter,
    Space,
    Backspace,
    Delete,
    SelectAll,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Default,
    Hand,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    Button,
    Field,
    Slider,
}
/// Something on screen, for someone who hears it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    pub key: Key,
    pub role: Role,
    pub words: String,
    /// What a field says, or how far a slider is.
    pub value: String,
    pub area: Area,
    pub disabled: bool,
}
impl Spoken {
    /// All of it in one sentence.
    pub fn aloud(&self) -> String {
        let mut out = self.words.clone();
        if !self.value.is_empty() {
            out += &format!(", {}", self.value);
        }
        out += match self.role {
            Role::Text => "",
            Role::Button => ", button",
            Role::Field => ", text field",
            Role::Slider => ", slider",
        };
        if self.disabled {
            out += ", not available";
        }
        out
    }
}

/// What the window should do after a pointer press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    None,
    Window,
}

pub struct Ui {
    theme: Rc<Theme>,
    pub texts: Texts,
    screen: Name,
    states: HashMap<Name, Value>,
    data: Rc<BTreeMap<String, Value>>,
    keep: HashMap<Key, Keep>,
    nodes: Vec<Node>,
    ghosts: Vec<Ghost>,
    globals: Env,
    now: f64,
    frame: u64,
    size: [f32; 2],
    /// The window changes its size, or the player drags something, so nothing may lag behind.
    rigid: bool,
    pointer: Option<[f32; 2]>,
    over: Vec<Key>,
    pressed: Option<Key>,
    /// What this press changed by closing a menu: the state, and what it was and is.
    closing: Vec<(Name, Value, Value)>,
    /// Where the pointer was when what it carries last changed places.
    carried: Option<[f32; 2]>,
    focus: Option<Key>,
    earlier: Vec<Key>,
    keyboard: bool,
    clicked: bool,
    /// What the pointer was on and what was open, for the sounds.
    heard: (Option<Key>, String),
    primed: Option<Key>,
    caret: usize,
    anchor: usize,
    /// The caret moved, so a long field has to scroll to it.
    follow: bool,
    pub calm: bool,
    /// Keep parts of a pixel in the layout, to follow another program's.
    pub exact: bool,
    moving: bool,
    timed: bool,
    commands: Vec<Command>,
    problem: Option<String>,
    pictures: HashMap<Name, Rc<Picture>>,
    /// Pictures of the resource pack that elements asked for and nobody offered yet.
    pub wanted: BTreeSet<Name>,
    /// Fonts from outside the theme.
    fonts: Vec<(Name, Vec<Vec<u8>>)>,
    /// Remember where each property was set, for an editor.
    pub watched: bool,
    /// Draw this element as if the pointer were over it.
    pub posed: Option<Key>,
    /// Lay out hidden elements too, and draw them faintly.
    pub reveal: bool,
    /// Values an editor shows in place of the host's or the theme's own.
    pub pretend: BTreeMap<String, Value>,
    /// Another language than English for what the theme shows.
    pub words: Option<Rc<Words>>,
}

struct Build<'a> {
    ui: &'a mut Ui,
    env: Env,
    calls: Calls,
}

impl Ui {
    pub fn new(
        theme: Rc<Theme>,
        screen: &str,
        data: BTreeMap<String, Value>,
        saved: &BTreeMap<String, Value>,
    ) -> Self {
        let mut ui = Self {
            texts: Texts::new(&theme.fonts),
            screen: screen.into(),
            states: HashMap::new(),
            data: Rc::new(data),
            keep: HashMap::new(),
            nodes: Vec::new(),
            ghosts: Vec::new(),
            globals: Vec::new(),
            now: 0.,
            frame: 0,
            size: [0.; 2],
            rigid: false,
            pointer: None,
            over: Vec::new(),
            pressed: None,
            closing: Vec::new(),
            carried: None,
            focus: None,
            earlier: Vec::new(),
            keyboard: false,
            clicked: false,
            heard: Default::default(),
            primed: None,
            caret: 0,
            follow: false,
            anchor: 0,
            exact: false,
            calm: false,
            moving: false,
            timed: false,
            commands: Vec::new(),
            problem: None,
            pictures: HashMap::new(),
            wanted: BTreeSet::new(),
            fonts: Vec::new(),
            watched: false,
            posed: None,
            reveal: false,
            pretend: BTreeMap::new(),
            words: None,
            theme: theme.clone(),
        };
        for state in &theme.file.states {
            let first = ui.eval(&state.first, &Vec::new());
            let value = match saved.get(&*state.name) {
                Some(v)
                    if state.saved
                        && std::mem::discriminant(v) == std::mem::discriminant(&first) =>
                {
                    v.clone()
                }
                _ => first,
            };
            ui.states.insert(state.name.clone(), value);
        }
        ui
    }

    /// Show another version of the same theme and keep everything else.
    /// Returns whether it brings other fonts, which its renderer has to forget.
    pub fn change_theme(&mut self, theme: Rc<Theme>) -> bool {
        let fonts = !Rc::ptr_eq(&theme.fonts, &self.theme.fonts);
        if fonts {
            self.texts = Texts::new(&theme.fonts);
            for (family, files) in &self.fonts {
                self.texts.offer(family, files);
            }
        }
        self.theme = theme.clone();
        for state in &theme.file.states {
            if !self.states.contains_key(&state.name) {
                let first = self.eval(&state.first, &Vec::new());
                self.states.insert(state.name.clone(), first);
            }
        }
        fonts
    }
    pub fn theme(&self) -> &Rc<Theme> {
        &self.theme
    }

    /// Everything on screen as layers, each after the one around it.
    pub fn layers(&self) -> Vec<Layer> {
        let mut out: Vec<Layer> = Vec::with_capacity(self.nodes.len());
        let mut of_node: Vec<Option<usize>> = vec![None; self.nodes.len()];
        let mut uses: HashMap<Key, usize> = HashMap::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let Some(p) = node.parent else { continue };
            let mut parent = of_node[p];
            let hidden = node.yes("hidden");
            let locked = node.yes("locked") || parent.is_some_and(|p| out[p].locked);
            for (at, key) in &node.calls[self.nodes[p].calls.len()..] {
                let next = out.len();
                let depth = parent.map_or(0, |p: usize| out[p].depth + 1);
                let slot = *uses.entry(*key).or_insert(next);
                if slot == next {
                    out.push(Layer {
                        at: *at as usize,
                        key: *key,
                        part: true,
                        kind: "part",
                        parent,
                        depth,
                        area: node.area,
                        scale: self.nodes[p].scale,
                        shown: node.shown,
                        hidden: false,
                        locked,
                        turn: node.turn,
                        words: String::new(),
                        node: i,
                    });
                } else if node.shown {
                    let layer = &mut out[slot];
                    layer.area = if layer.shown {
                        layer.area.join(&node.area)
                    } else {
                        node.area
                    };
                    layer.shown = true;
                }
                parent = Some(slot);
            }
            of_node[i] = Some(out.len());
            let words = match node.get("label") {
                Value::Null if node.kind == "text" => node.get("text").text(),
                Value::Null if node.kind == "image" => node.get("source").text(),
                Value::Null => node.get("piece").text(),
                label => label.text(),
            };
            out.push(Layer {
                at: node.at as usize,
                key: node.key,
                part: false,
                kind: node.kind,
                parent,
                depth: parent.map_or(0, |p| out[p].depth + 1),
                area: node.area,
                scale: node.scale,
                shown: node.shown,
                hidden,
                locked,
                turn: node.turn,
                words: words.to_string(),
                node: i,
            });
        }
        out
    }
    /// What a layer's property is right now. Text looks include what they inherit.
    pub fn layer_value(&self, layer: &Layer, name: &str) -> Value {
        let Some(node) = self.nodes.get(layer.node).filter(|_| !layer.part) else {
            return Value::Null;
        };
        match name {
            "color" => Value::Color(node.look.color),
            "size" => f64::from(node.look.size).into(),
            "weight" => f64::from(node.look.weight).into(),
            _ => node.get(name).clone(),
        }
    }
    /// Where the property that a layer shows was written.
    pub fn layer_source(&self, layer: &Layer, name: &str) -> Option<usize> {
        let node = self.nodes.get(layer.node).filter(|_| !layer.part)?;
        let set = node.sets.iter().rev().find(|s| s.0 == name)?;
        Some(set.1 as usize)
    }
    /// The kind, area, scale and rotation of the element that arranges a layer.
    pub fn layer_frame(&self, layer: &Layer) -> (&'static str, Area, f32, Turn) {
        let i = self.nodes.get(layer.node).and_then(|n| n.parent);
        let node = &self.nodes[i.unwrap_or(0)];
        (node.kind, node.area, node.scale, node.turn)
    }
    /// What a piece of a theme comes to, apart from names that only exist
    /// around one element.
    pub fn work_out(&mut self, value: &str) -> Value {
        match syntax::value(value) {
            Ok(e) => self.eval(&e, &Vec::new()),
            Err(_) => Value::Null,
        }
    }
    /// The value of one of the theme's own names.
    pub fn named(&self, name: &str) -> Value {
        let found = self.globals.iter().find(|g| *g.0 == *name);
        found.map(|g| g.1.clone()).unwrap_or_default()
    }
    /// Elements marked as standing in for something the host draws.
    pub fn pieces(&self) -> Vec<(String, Area, f32, bool)> {
        let found = self.nodes.iter().filter(|n| n.yes("piece"));
        found
            .map(|n| {
                let shown = n.shown && !n.yes("hidden");
                (n.get("piece").text().to_string(), n.area, n.scale, shown)
            })
            .collect()
    }
    /// The pieces that can be seen, with the part of the window that shows them
    /// and how far each is rotated around its middle.
    pub fn seen(&self) -> Vec<(String, Area, Area, f32)> {
        let found = self.nodes.iter().filter(|n| n.yes("piece") && n.shown);
        found
            .filter(|n| !n.yes("hidden"))
            .map(|n| {
                let name = n.get("piece").text().to_string();
                (name, n.turn.moved(&n.area), n.clip, n.turn.degrees())
            })
            .filter(|(_, area, clip, _)| {
                area.x < clip.x + clip.w
                    && clip.x < area.x + area.w
                    && area.y < clip.y + clip.h
                    && clip.y < area.y + area.h
            })
            .collect()
    }
    /// Whether something here would take a click at this point.
    /// The run of a text below the pointer, with the text's `piece`.
    pub fn run_at_pointer(&mut self) -> Option<(String, usize)> {
        let at = self.pointer?;
        let i = self.hit(at).filter(|i| self.nodes[*i].yes("runs"))?;
        let node = &self.nodes[i];
        let at = node.turn.back(at);
        let (style, scale) = (node.text.clone()?, node.scale.max(0.01));
        let p = pad(node);
        let inside = [
            (at[0] - node.area.x) / scale - p[3],
            (at[1] - node.area.y) / scale - p[0],
        ];
        let wide = node.area.w / scale - p[1] - p[3] + 0.5;
        let name = node.get("piece").text().to_string();
        let shaped = self.texts.shape(&style, Some(wide.max(1.)));
        let line = f32::from_bits(style.line);
        let on = |(from, run): (usize, &Run)| {
            let all = shaped.covered(&style.text, from, run.end);
            all.iter().any(|[x, y, w]| {
                (*x..x + w).contains(&inside[0]) && (*y..y + line).contains(&inside[1])
            })
        };
        Some((name, style.pieces().position(on)?))
    }
    pub fn covers(&self, at: [f32; 2]) -> bool {
        self.hit(at).is_some() || self.modal().is_some()
    }

    pub fn set_data(&mut self, data: BTreeMap<String, Value>) {
        self.data = Rc::new(data);
    }
    /// Change one name without going through all the others.
    pub fn set_datum(&mut self, name: &str, value: Value) {
        Rc::make_mut(&mut self.data).insert(name.into(), value);
    }
    /// Offer a picture that isn't part of the theme. Names must not be reused
    /// for a different picture, since the renderer keeps what it uploaded.
    pub fn set_picture(&mut self, name: &str, picture: Rc<Picture>) {
        if let Some(kind) = crate::gpu::live(name) {
            self.pictures
                .retain(|n, _| crate::gpu::live(n) != Some(kind));
        }
        self.pictures.insert(name.into(), picture);
    }
    /// Offer a picture or take it back.
    pub fn offer_picture(&mut self, name: &str, picture: Option<Rc<Picture>>) {
        match picture {
            Some(picture) => self.set_picture(name, picture),
            None => drop(self.pictures.remove(name)),
        }
    }
    /// Offer a font that isn't part of the theme, in files for its weights.
    /// It takes the place of one with the same name.
    pub fn fonts(&self) -> Vec<String> {
        self.texts.families()
    }
    pub fn set_font(&mut self, family: &str, files: Vec<Vec<u8>>) {
        self.texts.offer(family, &files);
        self.fonts.retain(|f| *f.0 != *family);
        self.fonts.push((family.into(), files));
    }
    /// Whether an image on the current page shows this picture.
    pub fn draws(&self, name: &str) -> bool {
        let mut images = self.nodes.iter().filter(|n| n.kind == "image");
        images.any(|n| *n.get("source").text() == *name)
    }
    pub fn has_picture(&self, name: &str) -> bool {
        self.pictures.contains_key(name)
    }
    /// Saved states to pass to `new` next time.
    pub fn saved(&self) -> BTreeMap<String, Value> {
        let states = self.theme.file.states.iter().filter(|s| s.saved);
        states
            .map(|s| (s.name.to_string(), self.states[&s.name].clone()))
            .collect()
    }
    pub fn state(&self, name: &str) -> Value {
        self.states.get(name).cloned().unwrap_or_default()
    }
    /// Set a declared state, for captures and tests.
    pub fn set_state(&mut self, name: &str, value: Value) -> bool {
        let Some(slot) = self.states.get_mut(name) else {
            return false;
        };
        if *slot != value {
            *slot = value;
            // Someone who is typing in it goes on after the new text.
            let bind = self
                .focused_input()
                .and_then(|i| self.nodes[i].bind.as_ref());
            if bind.is_some_and(|b| **b == *name) {
                self.caret = self.states[name].text().len();
                self.anchor = self.caret;
            }
        }
        true
    }
    /// What the host said about a name.
    pub fn lookup_data(&self, name: &str) -> Value {
        let own = self.pretend.get(name).or_else(|| self.data.get(name));
        own.cloned().unwrap_or_default()
    }
    /// Whether the pointer is holding something down.
    pub fn held(&self) -> bool {
        self.pressed.is_some()
    }
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }
    /// True while the next frame would differ without new input.
    pub fn moving(&self) -> bool {
        self.moving || (self.timed && !self.calm)
    }
    /// Whether something looks different depending on what the whole page lies on.
    pub fn needs_behind(&mut self, scale: f32) -> bool {
        let own = |m: &Mark| m.blend != Blend::Normal || matches!(m.paint, Paint::Glass { .. });
        self.paint(scale).iter().any(own)
    }
    pub fn take_problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    fn lookup(&mut self, name: &str, env: &Env) -> Value {
        if let Some((_, v)) = env.iter().rev().find(|(n, _)| **n == *name) {
            return v.clone();
        }
        if let Some((_, v)) = self.globals.iter().rev().find(|(n, _)| **n == *name) {
            return v.clone();
        }
        if let Some(v) = self.pretend.get(name) {
            return v.clone();
        }
        if let Some(v) = self.states.get(name).or_else(|| self.data.get(name)) {
            return v.clone();
        }
        match name {
            "width" => f64::from(self.size[0]).into(),
            "height" => f64::from(self.size[1]).into(),
            "time" => {
                self.timed = true;
                (if self.calm { 0. } else { self.now }).into()
            }
            _ => Value::Null,
        }
    }

    fn eval(&mut self, e: &Expr, env: &Env) -> Value {
        match e {
            Expr::Lit(v) => v.clone(),
            Expr::Name(name, _) => self.lookup(name, env),
            Expr::Field(e, name) => self.eval(e, env).field(name),
            Expr::List(list) => list.iter().map(|e| self.eval(e, env)).collect(),
            Expr::Call(name, args) => {
                let args: Vec<_> = args.iter().map(|e| self.eval(e, env)).collect();
                value::call(name, &args)
            }
            Expr::Not(e) => (!self.eval(e, env).truthy()).into(),
            Expr::Neg(e) => match self.eval(e, env) {
                Value::Num(n) => Value::Num(-n),
                Value::Percent(n) => Value::Percent(-n),
                _ => Value::Null,
            },
            Expr::If(test, yes, no) => {
                let branch = if self.eval(test, env).truthy() {
                    yes
                } else {
                    no
                };
                self.eval(branch, env)
            }
            Expr::Bin("and", a, b) => {
                let a = self.eval(a, env);
                if a.truthy() { self.eval(b, env) } else { a }
            }
            Expr::Bin("or", a, b) => {
                let a = self.eval(a, env);
                if a.truthy() { a } else { self.eval(b, env) }
            }
            Expr::Bin(op, a, b) => {
                let (a, b) = (self.eval(a, env), self.eval(b, env));
                match *op {
                    "==" => return (a == b).into(),
                    "!=" => return (a != b).into(),
                    "+" if matches!(a, Value::Text(_)) || matches!(b, Value::Text(_)) => {
                        let mut s = String::from(&*a.text());
                        s.push_str(&b.text());
                        s.truncate(s.floor_char_boundary(TEXT_LIMIT));
                        return s.as_str().into();
                    }
                    _ => {}
                }
                match (*op, &a, &b) {
                    ("*", Value::Percent(p), Value::Num(n))
                    | ("*", Value::Num(n), Value::Percent(p)) => {
                        return Value::Percent(p * n);
                    }
                    ("/", Value::Percent(p), Value::Num(n)) if *n != 0. => {
                        return Value::Percent(p / n);
                    }
                    _ => {}
                }
                let (Some(a), Some(b)) = (a.num(), b.num()) else {
                    return Value::Null;
                };
                match *op {
                    "+" => (a + b).into(),
                    "-" => (a - b).into(),
                    "*" => (a * b).into(),
                    "/" if b != 0. => (a / b).into(),
                    "<" => (a < b).into(),
                    ">" => (a > b).into(),
                    "<=" => (a <= b).into(),
                    ">=" => (a >= b).into(),
                    _ => Value::Null,
                }
            }
        }
    }

    fn refresh_globals(&mut self) {
        let theme = self.theme.clone();
        self.globals.clear();
        for (name, e) in &theme.file.lets {
            let v = self.eval(e, &Vec::new());
            self.globals.push((name.clone(), v));
        }
    }

    /// Build, animate and lay out one frame. Sizes are in logical pixels.
    pub fn update(&mut self, now: f64, size: [f32; 2]) {
        self.now = now;
        self.rigid = self.size != size || self.drags();
        self.size = size;
        self.frame += 1;
        self.moving = false;
        self.timed = false;
        self.texts.next_frame();
        self.refresh_globals();
        self.build();
        // Something new can sit under a still pointer after layout changes.
        let over = self.over_at_pointer();
        if over != self.over {
            self.over = over;
            self.moving = true;
        }
        if self.settle_focus() {
            self.moving = true;
        }
    }

    fn build(&mut self) {
        let theme = self.theme.clone();
        let Some((_, items)) = theme.file.screens.iter().find(|s| s.0 == self.screen) else {
            return;
        };
        let old = std::mem::take(&mut self.nodes);
        let mut build = Build {
            env: Vec::new(),
            calls: Calls::default(),
            ui: self,
        };
        let root = Element {
            kind: "box",
            at: Default::default(),
            items: items.clone(),
        };
        build.element(&root, None, 1, 0);
        let frame = self.frame;
        self.keep.retain(|_, k| k.frame == frame);
        self.layout();
        if std::mem::take(&mut self.follow) && self.show_caret() {
            self.layout();
        }
        self.haunt(old);
    }
    /// Whether the player holds a slider or carries something.
    fn drags(&self) -> bool {
        let held = self.pressed.and_then(|k| self.index(k));
        held.is_some_and(|i| self.nodes[i].handles("slide") || self.nodes[i].handles("carry"))
    }
    /// Whether things may take their time.
    fn flows(&self) -> bool {
        !self.calm && !self.watched && !self.reveal
    }
    /// Keep what is gone from the last frame for a moment, so that it can fade.
    fn haunt(&mut self, old: Vec<Node>) {
        let (now, keep, flows) = (self.now, &self.keep, self.flows());
        self.ghosts.retain(|g| {
            let back = keep.contains_key(&g.nodes[0].key);
            flows && !back && g.left(now) > 0. && keep.contains_key(&g.parent)
        });
        // Whatever is gone, with everything in it.
        let mut gone = Vec::new();
        let mut i = 0;
        while flows && i < old.len() {
            let first = i;
            i += 1;
            if keep.contains_key(&old[first].key) {
                continue;
            }
            while i < old.len() && old[i].parent.is_some_and(|p| p >= first) {
                i += 1;
            }
            if let Some(p) = old[first].parent
                && old[first].shown
                && old[first].look.flow > 0.
                && keep.contains_key(&old[p].key)
            {
                let slot = old[p].children.iter().position(|c| *c == first);
                let at = [old[p].area.x, old[p].area.y];
                gone.push((first..i, old[p].key, at, slot.unwrap_or(0)));
            }
        }
        let mut old = old.into_iter().enumerate();
        for (range, parent, at, slot) in gone {
            let first = range.start;
            let nodes = old.by_ref().skip_while(|(i, _)| *i < first);
            let nodes = nodes.take(range.len()).map(|(_, mut node)| {
                node.parent = node.parent.and_then(|p| p.checked_sub(first));
                node.children.iter_mut().for_each(|c| *c -= first);
                node
            });
            self.ghosts.push(Ghost {
                nodes: nodes.collect(),
                parent,
                at,
                slot,
                start: now,
            });
        }
        // What takes its place waits a moment, so that nobody reads both at once.
        for ghost in self.ghosts.iter().filter(|g| g.start == now) {
            let Some(p) = self.index(ghost.parent) else {
                continue;
            };
            for child in &self.nodes[p].children {
                let keep = self.keep.get_mut(&self.nodes[*child].key);
                if let Some(born) = keep.and_then(|k| k.born.as_mut())
                    && *born == now
                {
                    *born += f64::from(ghost.nodes[0].look.flow) * 0.0003;
                }
            }
        }
        self.moving |= !self.ghosts.is_empty();
    }
    /// Where an element shows inside its parent, which `stretches` while its own size changes.
    /// Also says whether this one's size changes.
    fn glide(&mut self, i: usize, to: [f32; 4], stretches: bool) -> ([f32; 4], bool) {
        let (now, flow, flows) = (self.now, self.nodes[i].look.flow, self.flows());
        let absolute = self.nodes[i].yes("absolute");
        let rigid = self.rigid || flow <= 0. || !flows || absolute && !stretches;
        let Some(keep) = self.keep.get_mut(&self.nodes[i].key) else {
            return (to, false);
        };
        let place = keep.place.get_or_insert(Place::still(to));
        if rigid {
            *place = Place::still(to);
        } else if place.to != to {
            let from = place.at(now, flow).0;
            *place = Place {
                from,
                to,
                start: now,
            };
        }
        let (at, moves) = place.at(now, flow);
        let born = keep.born.filter(|_| flow > 0.);
        let fade = born.map_or(1., |b| part(now, b, flow * 0.8));
        self.nodes[i].fade = if flows { fade } else { 1. };
        self.moving |= moves || self.nodes[i].fade < 1.;
        (at, moves && place.from[2..] != place.to[2..])
    }
    /// Scroll to the line with the caret. Returns whether anything moved.
    fn show_caret(&mut self) -> bool {
        let Some(i) = self.focused_input() else {
            return false;
        };
        let Some(shaped) = self.page(i) else {
            return false;
        };
        let text = self.content(i);
        let caret = text.floor_char_boundary(self.caret.min(text.len()));
        let (node, line) = (&self.nodes[i], shaped.buffer.metrics().line_height);
        let top = node.area.y + (pad(node)[0] + shaped.place(&text, caret)[1]) * node.scale;
        self.bring(i, top, line * node.scale, 10.)
    }

    fn layout(&mut self) {
        let mut tree: TaffyTree<usize> = TaffyTree::with_capacity(self.nodes.len());
        if self.exact {
            tree.disable_rounding();
        }
        let mut ids: Vec<NodeId> = Vec::with_capacity(self.nodes.len());
        for i in 0..self.nodes.len() {
            let look = match self.nodes[i].parent {
                Some(p) => self.nodes[p].look.clone(),
                None => Look {
                    color: [1.; 4],
                    size: 14.,
                    weight: 400.,
                    font: self.texts.family.clone(),
                    ring: [0.45, 0.65, 1., 1.],
                    pixel: 0.,
                    flow: 0.,
                },
            };
            let node = &mut self.nodes[i];
            node.look = Look {
                color: node.get("color").color().unwrap_or(look.color),
                size: node.num("size", look.size).clamp(1., 512.),
                weight: node.num("weight", look.weight),
                font: match node.get("font") {
                    Value::Text(f) => f.clone(),
                    _ => look.font,
                },
                ring: node.get("ring").color().unwrap_or(look.ring),
                pixel: node.num("pixel", look.pixel),
                flow: node.num("flow", look.flow).clamp(0., 2000.),
            };
            node.text = match node.kind {
                "text" if node.yes("runs") => Some(joined(node.get("runs"))),
                "text" => Some(said(&self.words, node, node.get("text"))),
                "input" => {
                    let value = node.bind.as_ref().and_then(|b| self.states.get(b));
                    let text = value.map(Value::text).unwrap_or_default();
                    // The caret needs a line of its own after the last break.
                    let more = node.yes("lines") && text.ends_with('\n');
                    Some(if more {
                        format!("{text}\u{200b}").into()
                    } else {
                        text
                    })
                }
                _ => None,
            }
            .map(|text| {
                let spacing = node.num("spacing", 0.) * 1000.;
                let text = &text[..text.floor_char_boundary(TEXT_LIMIT)];
                TextStyle {
                    text: text.into(),
                    runs: match node.kind {
                        "text" => runs(node.get("runs"), text, node.get("name_color").color()),
                        _ => Rc::default(),
                    },
                    names: node.get("name_font").text(),
                    family: node.look.font.clone(),
                    size: node.look.size.to_bits(),
                    line: (node.look.size * node.num("line", 1.45)).max(1.).to_bits(),
                    weight: node.look.weight.clamp(1., 1000.) as u16,
                    spacing: spacing.round() as i32,
                    wrap: node.yes(if node.kind == "text" { "wrap" } else { "lines" }),
                    align: match &*node.get("text_align").text() {
                        "center" => 1,
                        "end" | "right" => 2,
                        _ => 0,
                    },
                }
            });
            let id = tree
                .new_leaf_with_context(layout_style(node, self.reveal), i)
                .expect("a new leaf is always valid");
            ids.push(id);
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let children: Vec<_> = node.children.iter().map(|c| ids[*c]).collect();
            tree.set_children(ids[i], &children).expect("known nodes");
        }
        let Some(root) = ids.first() else { return };
        let (texts, nodes) = (&mut self.texts, &self.nodes);
        let space = Size {
            width: AvailableSpace::Definite(self.size[0]),
            height: AvailableSpace::Definite(self.size[1]),
        };
        let done = tree.compute_layout_with_measure(*root, space, |known, space, _, i, _| {
            let Some(style) = i.and_then(|i| nodes[*i].text.as_ref()) else {
                return Size::ZERO;
            };
            let width = known.width.or(match space.width {
                AvailableSpace::Definite(w) => Some(w),
                AvailableSpace::MinContent if style.wrap => Some(1.),
                _ => None,
            });
            let [w, h] = texts.shape(style, width).size;
            Size {
                width: known.width.unwrap_or(w.ceil()),
                height: known.height.unwrap_or(h),
            }
        });
        if done.is_err() {
            return;
        }
        let reveal = self.reveal;
        // Resolve positions, transforms, clips and visibility from the top down.
        let window = Area {
            x: 0.,
            y: 0.,
            w: self.size[0],
            h: self.size[1],
        };
        let mut stretches = vec![false; ids.len()];
        for (i, id) in ids.iter().enumerate() {
            let mut l = *tree.layout(*id).expect("known nodes");
            let to = [l.location.x, l.location.y, l.size.width, l.size.height];
            let above = self.nodes[i].parent.is_some_and(|p| stretches[p]);
            let ([x, y, w, h], stretched) = self.glide(i, to, above);
            stretches[i] = stretched;
            (l.location.x, l.location.y) = (x, y);
            // Words and pictures would bend.
            if matches!(self.nodes[i].kind, "box" | "row" | "column") {
                (l.size.width, l.size.height) = (w, h);
            }
            let (mut at, mut scale, mut clip, mut shown) = ([0.; 2], 1., window, true);
            let (mut turn, mut clip_turn, mut blend) = (Turn::NONE, Turn::NONE, Blend::Normal);
            if let Some(p) = self.nodes[i].parent {
                let parent = &self.nodes[p];
                let scroll = self.keep.get(&parent.key).map_or(0., |k| k.scroll);
                let absolute = self.nodes[i].yes("absolute");
                at = [
                    parent.area.x,
                    parent.area.y - if absolute { 0. } else { scroll * parent.scale },
                ];
                scale = parent.scale;
                clip = parent.clip;
                shown = parent.shown;
                (turn, clip_turn, blend) = (parent.turn, parent.clip_turn, parent.blend);
                if parent.clips() {
                    // shortcut: something rotated that cuts off its contents no longer
                    // counts what cuts it off itself; needs a second clip if a theme does both.
                    clip = if turn == clip_turn {
                        clip.cut(&parent.shape())
                    } else {
                        parent.shape()
                    };
                    clip_turn = turn;
                }
            }
            let node = &mut self.nodes[i];
            let own = node.num("scale", 1.).clamp(0., 20.);
            let (w, h) = (l.size.width * scale, l.size.height * scale);
            // Percentages move an element by its own size.
            let by = |v: &Value, size: f32| match v {
                Value::Percent(p) => *p as f32 / 100. * size,
                v => v.num().filter(|n| n.is_finite()).unwrap_or(0.) as f32,
            };
            let x = by(node.get("x"), l.size.width);
            let y = by(node.get("y"), l.size.height);
            // Something held at an edge stays there when its scale changes.
            let absolute = node.yes("absolute");
            let hold = |near: &str, far: &str, by: &str| match node.get(by) {
                _ if !absolute => 0.5,
                Value::Percent(p) => (*p as f32 / -100.).clamp(0., 1.),
                _ => match (node.get(near), node.get(far)) {
                    (Value::Null, Value::Null) => 0.5,
                    (_, Value::Null) => 0.,
                    (Value::Null, _) => 1.,
                    _ => 0.5,
                },
            };
            let (hx, hy) = (hold("left", "right", "x"), hold("top", "bottom", "y"));
            node.area = Area {
                x: at[0] + (l.location.x + x) * scale + w * (1. - own) * hx,
                y: at[1] + (l.location.y + y) * scale + h * (1. - own) * hy,
                w: w * own,
                h: h * own,
            };
            node.scale = scale * own;
            let degrees = node.num("rotate", 0.);
            node.turn = if degrees == 0. {
                turn
            } else {
                turn.with(&Turn::about(degrees, &node.area))
            };
            node.clip_turn = clip_turn;
            node.blend = match &*node.get("blend").text() {
                "add" => Blend::Add,
                "multiply" => Blend::Multiply,
                "normal" => Blend::Normal,
                _ => blend,
            };
            node.clip = clip;
            node.shown = shown && node.num("opacity", 1.) > 0.01 && (reveal || !node.yes("hidden"));
            if node.yes("scroll") {
                let most = (l.content_size.height - l.size.height).max(0.);
                let Some(keep) = self.keep.get_mut(&node.key) else {
                    continue;
                };
                let end = matches!(node.get("scroll"), Value::Text(t) if **t == *"end");
                if end && keep.scroll >= keep.most - 1. && most > keep.most {
                    keep.scroll = most;
                    self.moving = true;
                }
                keep.most = most;
                let bound = node.bind.as_ref().and_then(|b| self.states.get(b));
                if let Some(to) = bound.and_then(Value::num)
                    && to != keep.told
                {
                    keep.scroll = to as f32 * most;
                    self.moving = true;
                }
                keep.scroll = keep.scroll.clamp(0., most);
                if let Some(bind) = &node.bind {
                    keep.told = f64::from(keep.scroll / most.max(1.));
                    let seen = f64::from((l.size.height / l.content_size.height.max(1.)).min(1.));
                    let size: Name = format!("{bind}_size").into();
                    for (name, value) in [(bind, keep.told), (&size, seen)] {
                        if let Some(state) = self.states.get_mut(name)
                            && state.num() != Some(value)
                        {
                            *state = value.into();
                            self.moving = true;
                        }
                    }
                }
            }
        }
    }

    // Input

    fn index(&self, key: Key) -> Option<usize> {
        self.nodes.iter().position(|n| n.key == key)
    }
    fn modal(&self) -> Option<usize> {
        self.nodes.iter().rposition(|n| n.yes("modal") && n.shown)
    }
    fn inside(&self, mut i: usize, outer: usize) -> bool {
        loop {
            if i == outer {
                return true;
            }
            match self.nodes[i].parent {
                Some(p) => i = p,
                None => return false,
            }
        }
    }
    fn hit(&self, at: [f32; 2]) -> Option<usize> {
        let modal = self.modal();
        let i = self.nodes.iter().rposition(|n| n.solid() && n.holds(at))?;
        modal
            .is_none_or(|m| self.inside(i, m) || self.hangs(m))
            .then_some(i)
    }
    /// Whether something modal is a menu that a click elsewhere closes, with the rest in reach.
    fn hangs(&self, m: usize) -> bool {
        let (a, [w, h]) = (self.nodes[m].area, self.size);
        let covers = a.x <= 0. && a.y <= 0. && a.x + a.w >= w && a.y + a.h >= h;
        self.nodes[m].handles("outside") && !covers
    }
    fn climb(&self, from: Option<usize>, test: impl Fn(&Node) -> bool) -> Option<usize> {
        let mut at = from;
        while let Some(i) = at {
            if test(&self.nodes[i]) {
                return Some(i);
            }
            at = self.nodes[i].parent;
        }
        None
    }
    fn over_at_pointer(&self) -> Vec<Key> {
        let mut at = self.pointer.and_then(|p| self.hit(p));
        let mut out = Vec::new();
        while let Some(i) = at {
            if !self.nodes[i].disabled {
                out.push(self.nodes[i].key);
            }
            at = self.nodes[i].parent;
        }
        out
    }

    pub fn cursor(&self) -> Pointer {
        let hit = self.pointer.and_then(|p| self.hit(p));
        match self.climb(hit, Node::focusable) {
            Some(i) if self.nodes[i].kind == "input" => Pointer::Text,
            Some(_) => Pointer::Hand,
            None => Pointer::Default,
        }
    }

    /// The control under the pointer, or the one that the keyboard is on.
    pub fn touched(&self) -> Option<(Key, Area)> {
        let i = if self.keyboard {
            self.focus.and_then(|k| self.index(k))
        } else {
            let hit = self.pointer.and_then(|p| self.hit(p));
            self.climb(hit, Node::focusable)
        }?;
        Some((self.nodes[i].key, self.nodes[i].area))
    }
    /// The sound for what the player just did: `press`, `toggle`, `back` or `hover0` to `hover5`.
    /// `open` names what is open, and nothing is what the player goes back to.
    pub fn hear(&mut self, open: String, toggled: bool) -> Option<String> {
        let (at, click) = (self.touched(), std::mem::take(&mut self.clicked));
        let closed = open.is_empty() && !self.heard.1.is_empty();
        let sound = match at {
            _ if closed => "back".into(),
            _ if toggled => "toggle".into(),
            _ if click => "press".into(),
            // Moving along a row or a list plays a small scale.
            Some((key, area)) if self.heard.0 != Some(key) => {
                let step = (area.x / 160. + area.y / 48.) as i32;
                format!("hover{}", step.rem_euclid(6))
            }
            _ => String::new(),
        };
        self.heard = (at.map(|a| a.0), open);
        Some(sound).filter(|s| !s.is_empty())
    }
    /// Start over, so that nothing counts as closed.
    pub fn forget_heard(&mut self) {
        self.heard = Default::default();
    }

    pub fn pointer_moved(&mut self, at: Option<[f32; 2]>) {
        self.pointer = at;
        self.over = self.over_at_pointer();
        if let (Some([x, y]), Some(key)) = (at, self.pressed)
            && let Some(i) = self.index(key).filter(|i| self.nodes[*i].kind == "input")
        {
            self.caret = self.index_in(i, [x, y]);
        }
        self.slide_to_pointer();
        self.carry_to_pointer();
    }
    /// Everything from the same list that can change places with this.
    fn places(&self, i: usize) -> Vec<usize> {
        let same = |n: &Node| n.shown && n.at == self.nodes[i].at && n.handles("carry");
        (0..self.nodes.len())
            .filter(|n| same(&self.nodes[*n]))
            .collect()
    }
    fn carry_to_pointer(&mut self) {
        if let (Some(at), Some(key)) = (self.pointer, self.pressed)
            && let Some(i) = self.index(key).filter(|i| self.nodes[*i].handles("carry"))
        {
            // Large and small things would swap back and forth without a distance.
            let near = |p: [f32; 2]| (p[0] - at[0]).hypot(p[1] - at[1]) < CARRY;
            let all = self.places(i);
            let over = all.iter().position(|n| self.nodes[*n].holds(at));
            if let Some(over) = over.filter(|o| all[*o] != i)
                && !self.carried.is_some_and(near)
            {
                self.carried = Some(at);
                self.fire_with(i, "carry", &[("over", (over as f64).into())]);
            }
        }
    }
    fn slide_to_pointer(&mut self) {
        if let (Some(at), Some(key)) = (self.pointer, self.pressed)
            && let Some(i) = self.index(key)
        {
            let [x, y] = self.nodes[i].turn.back(at);
            let area = self.nodes[i].area;
            let down = (y - area.y) / area.h.max(1.);
            self.slide(i, (x - area.x) / area.w.max(1.), down);
        }
    }
    fn slide(&mut self, i: usize, at: f32, down: f32) {
        let [at, down] = [at, down].map(|n| f64::from(n.clamp(0., 1.)));
        self.fire_with(i, "slide", &[("at", at.into()), ("down", down.into())]);
    }

    pub fn pointer_down(&mut self) -> Grab {
        let hit = self.pointer.and_then(|p| self.hit(p));
        let target = self.climb(hit, |n| n.focusable() || n.disabled);
        self.keyboard = false;
        self.closing.clear();
        if let Some(m) = self.modal() {
            if hit == Some(m) {
                self.fire(m, "outside");
                return Grab::None;
            }
            if self.hangs(m) && hit.is_none_or(|i| !self.inside(i, m)) {
                let before = self.states.clone();
                self.fire(m, "outside");
                let closing = before.into_iter().filter_map(|(name, was)| {
                    let now = self.states.get(&name).filter(|now| **now != was)?.clone();
                    Some((name, was, now))
                });
                self.closing = closing.collect();
            }
        }
        let Some(i) = target.filter(|i| self.nodes[*i].focusable()) else {
            if hit.is_some() {
                self.set_focus(None);
            }
            // Empty space moves the window when the theme marks it for dragging.
            let blocked = target
                .is_some_and(|i| self.nodes[i].handles("click") || self.nodes[i].handles("slide"));
            let drag = !blocked && self.climb(hit, |n| n.yes("drag")).is_some();
            return if drag { Grab::Window } else { Grab::None };
        };
        let key = self.nodes[i].key;
        self.pressed = Some(key);
        self.carried = None;
        self.set_focus(Some(key));
        if self.nodes[i].kind == "input" {
            self.caret = self.index_in(i, self.pointer.unwrap_or_default());
            self.anchor = self.caret;
        }
        self.slide_to_pointer();
        Grab::None
    }

    pub fn pointer_up(&mut self) {
        let Some(key) = self.pressed.take() else {
            return;
        };
        if self.over.contains(&key)
            && let Some(i) = self.index(key)
        {
            self.fire(i, "click");
            // The button that opened a menu closes it, instead of opening it again.
            for (name, was, now) in std::mem::take(&mut self.closing) {
                if self.states.get(&name) == Some(&was) {
                    self.states.insert(name, now);
                }
            }
        }
    }

    /// Scroll or swipe. Positive y moves the content up.
    pub fn wheel(&mut self, x: f32, y: f32) {
        let hit = self.pointer.and_then(|p| self.hit(p));
        if x.abs() > y.abs() {
            let event = if x > 0. { "swipe_left" } else { "swipe_right" };
            if let Some(i) = self.climb(hit, |n| n.handles(event)) {
                self.fire(i, event);
            }
        } else if let Some(i) = self
            // A list that shows all it has leaves the wheel to what it is in.
            .climb(hit, |n| {
                n.yes("scroll") && self.keep.get(&n.key).is_some_and(|k| k.most > 0.)
            })
            .or_else(|| self.climb(hit, |n| n.yes("scroll")))
            .or_else(|| self.main_scroll())
            && let Some(keep) = self.keep.get_mut(&self.nodes[i].key)
        {
            keep.scroll += y;
        }
    }
    /// What the wheel moves while the pointer is somewhere else.
    fn main_scroll(&self) -> Option<usize> {
        let mut all = 0..self.nodes.len();
        all.find(|i| {
            let n = &self.nodes[*i];
            n.shown && n.yes("scroll") && n.yes("default")
        })
    }

    fn set_focus(&mut self, key: Option<Key>) {
        if self.focus == key {
            return;
        }
        if let Some(i) = self.focused_input() {
            self.fire(i, "leave");
        }
        self.focus = key;
        if let Some(i) = key.and_then(|k| self.index(k))
            && let Some(text) = self.nodes[i]
                .text
                .as_ref()
                .filter(|_| self.nodes[i].kind == "input")
        {
            self.caret = text.text.len();
            // The usual way to enter a field selects what it says.
            let after = &*self.nodes[i].get("caret").text() == "end";
            self.anchor = if after { self.caret } else { 0 };
        }
    }

    /// Follow autofocus and dialogs. Return focus to where it was when they close.
    fn settle_focus(&mut self) -> bool {
        let before = (self.focus, self.primed);
        let usable = |ui: &Self, key: Key| {
            let modal = ui.modal();
            ui.index(key)
                .is_some_and(|i| ui.nodes[i].focusable() && modal.is_none_or(|m| ui.inside(i, m)))
        };
        // It counts again each time it turns on.
        for n in &self.nodes {
            if !n.yes("autofocus")
                && let Some(keep) = self.keep.get_mut(&n.key)
            {
                keep.motions.remove("autofocus");
            }
        }
        let start = self.nodes.iter().rposition(|n| {
            n.focusable()
                && n.yes("autofocus")
                && self
                    .keep
                    .get(&n.key)
                    .is_some_and(|k| !k.motions.contains_key("autofocus"))
        });
        if let Some(i) = start {
            let key = self.nodes[i].key;
            let done = Motion {
                from: Value::Null,
                to: Value::Null,
                start: 0.,
                timing: Timing {
                    ms: 0.,
                    ease: Ease::Linear,
                },
            };
            if let Some(keep) = self.keep.get_mut(&key) {
                keep.motions.insert("autofocus", done);
            }
            if let Some(old) = self.focus {
                self.earlier.push(old);
            }
            self.set_focus(Some(key));
        }
        if self.focus.is_some_and(|k| !usable(self, k)) {
            self.focus = None;
            while let Some(old) = self.earlier.pop() {
                if usable(self, old) {
                    self.set_focus(Some(old));
                    break;
                }
            }
        }
        self.primed = self
            .focused_input()
            .and_then(|_| self.default_target())
            .map(|i| self.nodes[i].key);
        before != (self.focus, self.primed)
    }
    fn default_target(&self) -> Option<usize> {
        let modal = self.modal();
        (0..self.nodes.len()).find(|&i| {
            let n = &self.nodes[i];
            n.focusable() && n.yes("default") && modal.is_none_or(|m| self.inside(i, m))
        })
    }
    fn focused_input(&self) -> Option<usize> {
        let i = self.index(self.focus?)?;
        (self.nodes[i].kind == "input").then_some(i)
    }
    pub fn typing(&self) -> bool {
        self.focused_input().is_some()
    }

    fn step_focus(&mut self, back: bool) {
        let modal = self.modal();
        let list: Vec<_> = (0..self.nodes.len())
            .filter(|&i| self.nodes[i].focusable() && modal.is_none_or(|m| self.inside(i, m)))
            .collect();
        if list.is_empty() {
            return;
        }
        let at = self
            .focus
            .and_then(|k| list.iter().position(|i| self.nodes[*i].key == k));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => list.len() - 1,
            (Some(i), false) => (i + 1) % list.len(),
            (Some(i), true) => (i + list.len() - 1) % list.len(),
        };
        self.keyboard = true;
        self.set_focus(Some(self.nodes[list[next]].key));
        self.reveal(list[next]);
    }
    /// Move to the nearest control in a direction.
    fn go(&mut self, way: [f32; 2]) {
        let Some(from) = self.focus.and_then(|k| self.index(k)) else {
            return self.step_focus(way[0] + way[1] < 0.);
        };
        let modal = self.modal();
        let a = self.nodes[from].area;
        let far = |i: usize| {
            let b = self.nodes[i].area;
            // How far its near edge is along the way, and how far it is off to the side.
            let along = if way[0] != 0. {
                (b.x + b.w / 2. - a.x - a.w / 2.) * way[0]
            } else {
                (b.y + b.h / 2. - a.y - a.h / 2.) * way[1]
            };
            let gap = |a: f32, aw: f32, b: f32, bw: f32| (b - a - aw).max(a - b - bw);
            let (ahead, side) = if way[0] != 0. {
                (gap(a.x, a.w, b.x, b.w), gap(a.y, a.h, b.y, b.h))
            } else {
                (gap(a.y, a.h, b.y, b.h), gap(a.x, a.w, b.x, b.w))
            };
            // Something inside or around this one isn't further along.
            let apart = !self.inside(i, from) && !self.inside(from, i);
            (along > 1. && apart && (way[0] == 0. || side < 0.))
                .then_some(ahead.max(0.) + side.max(0.) * 3. + along * 0.01)
        };
        let next = (0..self.nodes.len())
            .filter(|&i| self.nodes[i].focusable() && modal.is_none_or(|m| self.inside(i, m)))
            .filter_map(|i| Some((far(i)?, i)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.keyboard = true;
        if let Some((_, i)) = next {
            self.set_focus(Some(self.nodes[i].key));
            self.reveal(i);
        }
    }
    /// Scroll the focused element into view.
    fn reveal(&mut self, i: usize) {
        let area = self.nodes[i].area;
        self.bring(i, area.y, area.h, 24.);
    }
    /// Scroll what holds an element until this height of it shows.
    fn bring(&mut self, i: usize, top: f32, high: f32, margin: f32) -> bool {
        let Some(s) = self.climb(self.nodes[i].parent, |n| n.yes("scroll")) else {
            return false;
        };
        let (view, scale) = (self.nodes[s].area, self.nodes[s].scale);
        let above = top - margin - view.y;
        let below = top + high + margin - (view.y + view.h);
        let by = if above < 0. { above } else { below.max(0.) };
        if let Some(keep) = self.keep.get_mut(&self.nodes[s].key) {
            keep.scroll += by / scale.max(0.01);
        }
        by != 0.
    }

    pub fn press(&mut self, press: Press) {
        if let Press::PageUp | Press::PageDown = press {
            let focus = self.focus.and_then(|k| self.index(k));
            let near = self.climb(focus, |n| n.yes("scroll"));
            if let Some(i) = near.or_else(|| self.main_scroll()) {
                let by = self.nodes[i].area.h / self.nodes[i].scale.max(0.01) * 0.85;
                if let Some(keep) = self.keep.get_mut(&self.nodes[i].key) {
                    keep.scroll += if press == Press::PageUp { -by } else { by };
                }
            }
            return;
        }
        if let Some(i) = self.focused_input() {
            self.follow = true;
            match press {
                Press::Enter if self.nodes[i].yes("lines") => return self.insert("\n"),
                Press::Up | Press::Down if self.nodes[i].yes("lines") => {
                    if let Some(shaped) = self.page(i) {
                        let text = self.content(i);
                        let line = shaped.buffer.metrics().line_height;
                        let [x, y] = shaped.place(&text, self.caret.min(text.len()));
                        let way = if press == Press::Up { -0.5 } else { 1.5 };
                        self.caret = match y + line * way {
                            up if up < 0. => 0,
                            down if down > shaped.size[1] => text.len(),
                            y => shaped.index_near(&text, [x, y]),
                        };
                        self.anchor = self.caret;
                    }
                    return;
                }
                Press::Tab { .. } | Press::Up | Press::Down => {}
                Press::Enter => {
                    if self.nodes[i].handles("submit") {
                        self.fire(i, "submit");
                    } else if let Some(target) = self.default_target() {
                        self.fire(target, "click");
                    }
                    return;
                }
                _ => return self.edit(i, press),
            }
        }
        if let Some(i) = self.focus.and_then(|k| self.index(k))
            && self.nodes[i].handles("slide")
        {
            let (at, step) = (
                self.nodes[i].num("value", 0.),
                self.nodes[i].num("step", 0.05),
            );
            let to = match press {
                Press::Left { .. } => Some(at - step),
                Press::Right { .. } => Some(at + step),
                Press::Home { .. } => Some(0.),
                Press::End { .. } => Some(1.),
                _ => None,
            };
            if let Some(to) = to {
                self.keyboard = true;
                return self.slide(i, to, 0.5);
            }
        }
        if let Some(i) = self.focus.and_then(|k| self.index(k))
            && self.nodes[i].handles("carry")
        {
            let all = self.places(i);
            let now = all.iter().position(|n| *n == i).unwrap_or(0);
            let to = match press {
                Press::Left { .. } | Press::Up => now.saturating_sub(1),
                Press::Right { .. } | Press::Down => (now + 1).min(all.len() - 1),
                _ => usize::MAX,
            };
            if to < all.len() {
                self.keyboard = true;
                if to != now {
                    self.fire_with(i, "carry", &[("over", (to as f64).into())]);
                }
                return;
            }
        }
        match press {
            Press::Tab { back } => self.step_focus(back),
            Press::Up => self.go([0., -1.]),
            Press::Down => self.go([0., 1.]),
            Press::Left { .. } => self.go([-1., 0.]),
            Press::Right { .. } => self.go([1., 0.]),
            Press::Enter | Press::Space => {
                self.keyboard = true;
                if let Some(i) = self.focus.and_then(|k| self.index(k)) {
                    self.fire(i, "click");
                }
            }
            _ => {}
        }
    }

    /// Run a theme shortcut such as "ctrl+k". Returns false when there is none.
    pub fn shortcut(&mut self, name: &str) -> bool {
        let theme = self.theme.clone();
        let Some((_, actions)) = theme.file.keys.iter().find(|k| *k.0 == *name) else {
            return false;
        };
        self.keyboard = true;
        self.run(actions, &Vec::new());
        true
    }

    // Text editing

    fn index_in(&mut self, i: usize, at: [f32; 2]) -> usize {
        let [x, y] = self.nodes[i].turn.back(at);
        if let Some(shaped) = self.page(i) {
            let node = &self.nodes[i];
            let (p, scale) = (pad(node), node.scale.max(0.01));
            let at = [
                (x - node.area.x) / scale - p[3],
                (y - node.area.y) / scale - p[0],
            ];
            return shaped.index_near(&self.content(i), at);
        }
        let node = &self.nodes[i];
        let (left, scale) = (
            node.area.x + pad(node)[3] * node.scale,
            node.scale.max(0.01),
        );
        let Some(style) = node.text.clone() else {
            return 0;
        };
        let shift = self.shift(i);
        let shaped = self.texts.shape(&style, None);
        shaped
            .index_at((x - left) / scale + shift)
            .min(style.text.len())
    }
    /// The shaped text of a field with several lines.
    fn page(&mut self, i: usize) -> Option<std::rc::Rc<Shaped>> {
        let node = &self.nodes[i];
        let p = pad(node);
        let wide = node.area.w / node.scale.max(0.01) - p[1] - p[3];
        let style = node.text.clone().filter(|_| node.yes("lines"))?;
        Some(self.texts.shape(&style, Some(wide)))
    }
    /// How far long text has moved left to keep the caret in view.
    fn shift(&mut self, i: usize) -> f32 {
        let node = &self.nodes[i];
        let centered = &*node.get("text_align").text() == "center";
        let focused = self.focus == Some(node.key);
        if !focused && !centered {
            return 0.;
        }
        let p = pad(node);
        let room = node.area.w / node.scale.max(0.01) - p[1] - p[3] - 2.;
        let Some(style) = node.text.clone() else {
            return 0.;
        };
        if centered {
            let wide = self.texts.shape(&style, None).size[0];
            if wide < room {
                return (wide - room) / 2.;
            }
        }
        if !focused {
            return 0.;
        }
        let caret = self.caret.min(style.text.len());
        (self.texts.shape(&style, None).caret(caret) - room).max(0.)
    }
    fn content(&self, i: usize) -> String {
        let bind = self.nodes[i].bind.as_ref();
        bind.and_then(|b| self.states.get(b))
            .map(|v| v.text().to_string())
            .unwrap_or_default()
    }
    fn selection(&self, text: &str) -> (usize, usize) {
        let a = text.floor_char_boundary(self.anchor.min(text.len()));
        let b = text.floor_char_boundary(self.caret.min(text.len()));
        (a.min(b), a.max(b))
    }
    pub fn selected_text(&self) -> Option<String> {
        let text = self.content(self.focused_input()?);
        let (a, b) = self.selection(&text);
        (a < b).then(|| text[a..b].to_string())
    }
    /// Replace the selection. Used for typing, pasting and cutting.
    pub fn insert(&mut self, add: &str) {
        let Some(i) = self.focused_input() else {
            return;
        };
        let mut text = self.content(i);
        let (a, b) = self.selection(&text);
        let limit = self.nodes[i]
            .num("limit", 200.)
            .clamp(1., TEXT_LIMIT as f32) as usize;
        let room = limit.saturating_sub(text.chars().count() - text[a..b].chars().count());
        let lines = self.nodes[i].yes("lines");
        let fits = |c: &char| !c.is_control() || lines && *c == '\n';
        let add: String = add.chars().filter(fits).take(room).collect();
        text.replace_range(a..b, &add);
        self.caret = a + add.len();
        self.anchor = self.caret;
        self.follow = true;
        self.store(i, text);
    }
    fn store(&mut self, i: usize, text: String) {
        if let Some(name) = self.nodes[i].bind.clone() {
            self.states.insert(name, text.as_str().into());
            self.fire(i, "change");
        }
    }
    fn edit(&mut self, i: usize, press: Press) {
        let text = self.content(i);
        let (a, b) = self.selection(&text);
        self.caret = text.floor_char_boundary(self.caret.min(text.len()));
        let lines = self.nodes[i].yes("lines");
        let previous = |at: usize| text[..at].char_indices().next_back().map_or(0, |c| c.0);
        let next = |at: usize| text[at..].chars().next().map_or(at, |c| at + c.len_utf8());
        let select = match press {
            Press::Space => return self.insert(" "),
            Press::Backspace | Press::Delete => {
                if a == b {
                    self.anchor = a;
                    self.caret = if press == Press::Delete {
                        next(a)
                    } else {
                        previous(a)
                    };
                }
                return self.insert("");
            }
            Press::SelectAll => {
                self.anchor = 0;
                self.caret = text.len();
                return;
            }
            Press::Left { select } => {
                self.caret = if select || a == b {
                    previous(self.caret)
                } else {
                    a
                };
                select
            }
            Press::Right { select } => {
                self.caret = if select || a == b {
                    next(self.caret)
                } else {
                    b
                };
                select
            }
            Press::Home { select } => {
                let start = text[..self.caret].rfind('\n').filter(|_| lines);
                self.caret = start.map_or(0, |i| i + 1);
                select
            }
            Press::End { select } => {
                let end = text[self.caret..].find('\n').filter(|_| lines);
                self.caret = end.map_or(text.len(), |i| self.caret + i);
                select
            }
            _ => return,
        };
        if !select {
            self.anchor = self.caret;
        }
    }

    // Actions

    fn fire(&mut self, i: usize, event: &str) {
        self.fire_with(i, event, &[]);
    }
    fn fire_with(&mut self, i: usize, event: &str, extra: &[(&str, Value)]) {
        if self.nodes[i].disabled {
            return;
        }
        let found: Vec<_> = self.nodes[i]
            .handlers
            .iter()
            .filter(|h| h.0 == event)
            .map(|h| (h.1.clone(), h.2.clone()))
            .collect();
        self.clicked |= event == "click" && !found.is_empty();
        for (actions, mut env) in found {
            env.extend(extra.iter().map(|(n, v)| (Name::from(*n), v.clone())));
            self.run(&actions, &env);
        }
    }
    fn run(&mut self, actions: &[Action], env: &Env) {
        for action in actions {
            self.refresh_globals();
            match action {
                Action::Set(name, e, _) => {
                    let v = self.eval(e, env);
                    self.states.insert(name.clone(), v);
                }
                Action::If(test, yes, no) => {
                    let branch = if self.eval(test, env).truthy() {
                        yes
                    } else {
                        no
                    };
                    self.run(branch, env);
                }
                Action::Call(name, args, _) => {
                    let args = args.iter().map(|e| self.eval(e, env)).collect();
                    self.commands.push(Command {
                        name: name.clone(),
                        args,
                    });
                }
            }
        }
    }

    // Lookups for tests and accessibility

    /// Accessible name, kind and area of everything a person can use, in focus order.
    pub fn controls(&self) -> Vec<(String, &'static str, Area)> {
        (0..self.nodes.len())
            .filter(|&i| self.nodes[i].focusable())
            .map(|i| (self.label(i), self.nodes[i].kind, self.nodes[i].area))
            .collect()
    }
    fn label(&self, i: usize) -> String {
        match self.nodes[i].get("label") {
            Value::Null if self.nodes[i].kind == "input" => said(
                &self.words,
                &self.nodes[i],
                self.nodes[i].get("placeholder"),
            )
            .to_string(),
            Value::Null => self.words(i),
            v => said(&self.words, &self.nodes[i], v).to_string(),
        }
    }
    /// Everything on screen in reading order. While a dialog is open, only what is in it.
    pub fn spoken(&self) -> Vec<Spoken> {
        let modal = self.modal();
        let mut out = Vec::new();
        // Words in a button belong to it.
        let mut inside = None;
        for i in 0..self.nodes.len() {
            if !self.nodes[i].shown
                || modal.is_some_and(|m| !self.inside(i, m))
                || inside.is_some_and(|b| self.inside(i, b))
            {
                continue;
            }
            if let Some(one) = self.speak(i) {
                if one.role != Role::Text {
                    inside = Some(i);
                }
                if !one.words.is_empty() || !one.value.is_empty() {
                    out.push(one);
                }
            }
        }
        out
    }
    fn speak(&self, i: usize) -> Option<Spoken> {
        let node = &self.nodes[i];
        let role = match node.kind {
            "input" => Role::Field,
            _ if node.handles("slide") => Role::Slider,
            _ if node.handles("click") || node.handles("carry") => Role::Button,
            "text" => Role::Text,
            _ => return None,
        };
        let words = match (role, &node.text) {
            (Role::Text, Some(text)) => text.text.to_string(),
            _ => self.label(i),
        };
        let value = match role {
            Role::Field => self.content(i),
            Role::Slider => format!("{:.0} percent", node.num("value", 0.) * 100.),
            _ => String::new(),
        };
        Some(Spoken {
            key: node.key,
            role,
            words,
            value,
            area: node.area,
            disabled: node.disabled,
        })
    }
    /// The control under the pointer, or the one that the keyboard is on.
    pub fn touched_spoken(&self) -> Option<Spoken> {
        self.speak(self.index(self.touched()?.0)?)
    }
    /// The one that hears the keyboard.
    pub fn focus(&self) -> Option<Key> {
        self.focus.filter(|k| self.index(*k).is_some())
    }
    /// Move the keyboard to something, and into view.
    pub fn focus_on(&mut self, key: Key) {
        if let Some(i) = self.index(key).filter(|i| self.nodes[*i].focusable()) {
            self.keyboard = true;
            self.set_focus(Some(key));
            self.reveal(i);
        }
    }
    fn words(&self, i: usize) -> String {
        let mut out = String::new();
        for n in (i..self.nodes.len()).filter(|&n| self.inside(n, i)) {
            if let ("text", Some(t)) = (self.nodes[n].kind, &self.nodes[n].text) {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&t.text);
            }
        }
        out
    }
    /// All visible text, for tests.
    pub fn shown_text(&self) -> Vec<String> {
        let shown = self.nodes.iter().filter(|n| n.shown && n.kind == "text");
        shown
            .filter_map(|n| n.text.as_ref().map(|t| t.text.to_string()))
            .collect()
    }
    pub fn focused(&self) -> Option<String> {
        Some(self.label(self.index(self.focus?)?))
    }

    // Drawing

    /// Drawing order for the current frame at the given display scale.
    pub fn paint(&mut self, dpi: f32) -> Vec<Mark> {
        let mut out = Vec::new();
        let mut ghosts = std::mem::take(&mut self.ghosts);
        self.paint_all(dpi, [1., 0.], &mut ghosts, &mut out);
        self.ghosts = ghosts;
        out
    }

    /// `under` is the opacity and the rounding of what all of it is in.
    fn paint_all(&mut self, dpi: f32, under: [f32; 2], ghosts: &mut [Ghost], out: &mut Vec<Mark>) {
        // Each ghost goes below whatever came after it.
        let mut due: Vec<(usize, usize, &mut Ghost)> = Vec::new();
        for ghost in ghosts {
            let Some(p) = self.index(ghost.parent) else {
                continue;
            };
            let next = self.nodes[p].children.get(ghost.slot).copied();
            let mut end = p + 1;
            while next.is_none() && end < self.nodes.len() && self.inside(end, p) {
                end += 1;
            }
            due.push((next.unwrap_or(end), p, ghost));
        }
        due.sort_by_key(|d| d.0);
        let mut due = due.into_iter().peekable();
        let mut opacity = vec![1.; self.nodes.len()];
        let mut clip_radius = vec![0.; self.nodes.len()];
        for i in 0..=self.nodes.len() {
            while let Some((_, p, ghost)) = due.next_if(|d| d.0 == i) {
                let parent = &self.nodes[p];
                let limit = if parent.clips() {
                    parent.clip.cut(&parent.shape())
                } else {
                    parent.clip
                };
                ghost.follow([parent.area.x, parent.area.y], limit);
                let under = [opacity[p] * ghost.left(self.now), clip_radius[p]];
                if parent.shown {
                    std::mem::swap(&mut self.nodes, &mut ghost.nodes);
                    self.paint_all(dpi, under, &mut [], out);
                    std::mem::swap(&mut self.nodes, &mut ghost.nodes);
                }
            }
            let Some(node) = self.nodes.get(i) else { break };
            let above = node.parent.map_or(under[0], |p| opacity[p]);
            opacity[i] = above * node.num("opacity", 1.).clamp(0., 1.) * node.fade;
            if node.yes("hidden") {
                opacity[i] *= 0.35;
            }
            clip_radius[i] = node.parent.map_or(under[1], |p| {
                let parent = &self.nodes[p];
                if parent.clips() {
                    // A square scroller keeps the rounding of what it fills.
                    match parent.corner(dpi, f32::MAX) {
                        r if r != 0. => r,
                        _ if parent.area == node.clip && parent.clip == parent.area => {
                            clip_radius[p]
                        }
                        _ => 0.,
                    }
                } else {
                    clip_radius[p]
                }
            });
            if !node.shown || opacity[i] <= 0.01 {
                continue;
            }
            self.mark(i, opacity[i], clip_radius[i], dpi, out);
        }
    }

    fn mark(&mut self, i: usize, opacity: f32, clip_radius: f32, dpi: f32, out: &mut Vec<Mark>) {
        let phys = |a: Area| Area {
            x: a.x * dpi,
            y: a.y * dpi,
            w: a.w * dpi,
            h: a.h * dpi,
        };
        let node = &self.nodes[i];
        let scale = node.scale * dpi;
        // Settled boxes sit on whole pixels so their edges stay sharp.
        let mut area = phys(node.shape());
        let (r, b) = ((area.x + area.w).round(), (area.y + area.h).round());
        area.x = area.x.round();
        area.y = area.y.round();
        area.w = r - area.x;
        area.h = b - area.y;
        let clip = phys(node.clip);
        let half = area.w.min(area.h) / 2.;
        let radius = node.corner(dpi, half);
        let px = |t: Turn| t.placed(dpi, [0.; 2]);
        let (turn, clip_turn, blend) = (px(node.turn), px(node.clip_turn), node.blend);
        let mut push = |area: Area, radius: f32, paint: Paint| {
            out.push(Mark {
                area,
                radius,
                opacity,
                clip,
                clip_radius,
                turn,
                clip_turn,
                blend,
                paint,
            });
        };
        let shadow = node.num("shadow", 0.) * scale;
        if shadow > 0. && node.kind != "text" {
            let color = node
                .get("shadow_color")
                .color()
                .unwrap_or([0., 0., 0., 0.35]);
            let y = node.num("shadow_y", 0.) * scale;
            push(
                Area {
                    y: area.y + y,
                    ..area
                },
                radius,
                Paint::Shadow {
                    color,
                    blur: shadow,
                    glow: false,
                },
            );
        }
        let glow = node.num("glow", 0.) * scale;
        if glow > 0. && !matches!(node.kind, "text" | "icon") {
            let color = node.get("glow_color").color().unwrap_or(node.look.color);
            push(
                area,
                radius,
                Paint::Shadow {
                    color,
                    blur: glow,
                    glow: true,
                },
            );
        }
        let a = node.get("fill").color();
        let fill = a.unwrap_or([0.; 4]);
        let end = node.get("fill2").color().unwrap_or(fill);
        let angle = node.num("angle", 0.);
        let border = node.num("border", 0.) * scale;
        let border = if border > 0. { border.max(1.) } else { 0. };
        let border_color = node.get("border_color").color().unwrap_or([0.; 4]);
        let glass = node.num("glass", 0.) * scale;
        let bend = node.num("bend", 0.) * scale;
        let lens = (bend > 0.).then(|| {
            let bevel = node.num("bevel", 12.) * scale;
            let bevel = bevel.clamp(1., half.max(1.));
            [bend, bevel, node.num("shine", 1.), node.num("fringe", 0.)]
        });
        if glass > 0. || lens.is_some() {
            push(
                area,
                radius,
                Paint::Glass {
                    blur: glass,
                    saturate: node.num("saturate", 1.25),
                    lens,
                    a: fill,
                    b: end,
                    angle,
                    border,
                    border_color,
                },
            );
        } else if fill[3] > 0. || end[3] > 0. || (border > 0. && border_color[3] > 0.) {
            push(
                area,
                radius,
                Paint::Fill {
                    a: fill,
                    b: end,
                    angle,
                    border,
                    border_color,
                    dash: node.num("dash", 0.) * scale,
                },
            );
        }
        let color = node.look.color;
        // The resource pack's picture if it has one, and the theme's otherwise.
        let mut picture = |from: &str| {
            let pack = node.get("pack").text();
            if !pack.is_empty() {
                let name: Name = format!("{PACK}{pack}").into();
                match self.pictures.get(&name) {
                    Some(p) => return Some((name, p)),
                    None => self.wanted.insert(pack),
                };
            }
            let name = node.get(from).text();
            let own = self.theme.pictures.get(&name);
            let found = own.or_else(|| self.pictures.get(&name))?;
            Some((name, found))
        };
        if node.yes("border_picture")
            && area.w > 0.
            && area.h > 0.
            && let Some((name, picture)) = picture("border_picture")
        {
            let size = [picture.width as f32, picture.height as f32];
            let edge = node.num("edge", 16.).clamp(1., 512.);
            let repeat = &*node.get("edges").text() == "repeat";
            let room = [area.w, area.h].map(|n| n - 2. * edge * scale);
            let tiles = [0, 1].map(|i| {
                let one = (size[i] - 2. * edge) * scale;
                if repeat && one > 0. {
                    (room[i] / one).round().max(1.)
                } else {
                    1.
                }
            });
            push(
                area,
                radius,
                Paint::Border {
                    name,
                    picture: picture.clone(),
                    edge: edge * scale,
                    cut: size.map(|n| (edge / n).min(0.5)),
                    tiles,
                    crisp: node.yes("crisp"),
                },
            );
        }
        match node.kind {
            "image" => {
                if let Some((name, picture)) = picture("source")
                    && area.w > 0.
                    && area.h > 0.
                {
                    let (iw, ih) = (picture.width as f32, picture.height as f32);
                    // Only a part of it: left, top, width and height.
                    let of = node.num("cut_of", 256.).max(1.);
                    let cut = node.get("cut").list();
                    let cut = (cut.len() == 4)
                        .then(|| [0, 1, 2, 3].map(|i| cut[i].num().unwrap_or(0.) as f32 / of));
                    let zoom = node.num("zoom", 1.).max(0.05);
                    let contain = &*node.get("fit").text() == "contain";
                    let (sx, sy) = (area.w / iw, area.h / ih);
                    let s = if contain { sx.min(sy) } else { sx.max(sy) } * zoom;
                    let (w, h) = (area.w / (iw * s), area.h / (ih * s));
                    let x = (1. - w) * node.num("focus_x", 0.5);
                    let y = (1. - h) * node.num("focus_y", 0.5);
                    push(
                        area,
                        radius,
                        Paint::Picture {
                            name,
                            picture: picture.clone(),
                            uv: cut.unwrap_or([x, y, w, h]),
                            crisp: node.get("crisp").truthy(),
                        },
                    );
                }
            }
            "icon" => {
                let view = match node.get("view") {
                    Value::Num(n) => [*n as f32; 2],
                    Value::List(l) if l.len() == 2 => {
                        [0, 1].map(|i| l[i].num().unwrap_or(24.) as f32)
                    }
                    _ => [24.; 2],
                };
                push(
                    phys(node.area),
                    0.,
                    Paint::Icon {
                        path: node.get("path").text(),
                        view: view.map(|v| v.clamp(1., 4096.)),
                        stroke: node.num("stroke", 0.),
                        color,
                    },
                );
            }
            _ => {}
        }
        if let Some(style) = node.text.clone() {
            let p = pad(node).map(|p| p * scale);
            let mut inner = phys(node.area);
            inner.x += p[3];
            inner.y += p[0];
            inner.w -= p[1] + p[3];
            inner.h -= p[0] + p[2];
            if self.texts.offered.contains(&style.family) {
                (inner.x, inner.y) = (inner.x.round(), inner.y.round());
            }
            if node.kind == "text" {
                // Layout rounds widths up. Keep fitting text on one line.
                let width = (inner.w / scale + 0.5).max(1.);
                let shaped = self.texts.shape(&style, Some(width));
                // Lines below and through what is shown that way.
                for (from, run) in style.pieces().filter(|(_, r)| r.struck || r.under) {
                    let size = f32::from_bits(style.size);
                    let paint = run.color.map_or(color, |c| c.map(|n| f32::from(n) / 255.));
                    let down = f32::from_bits(style.line) / 2. + size * 0.1;
                    for [x, y, w] in shaped.covered(&style.text, from, run.end) {
                        for by in [
                            run.struck.then_some(down - size * 0.02),
                            run.under.then_some(down + size * 0.36),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            let line = Area {
                                x: inner.x + x * scale,
                                y: (inner.y + (y + by) * scale).round(),
                                w: w * scale,
                                h: (size * 0.07 * scale).round().max(1.),
                            };
                            let fill = Paint::Fill {
                                a: paint,
                                b: paint,
                                angle: 0.,
                                border: 0.,
                                border_color: [0.; 4],
                                dash: 0.,
                            };
                            push(line, 0., fill);
                        }
                    }
                }
                if shadow > 0. {
                    let by = shadow.round().max(1.);
                    let shade = node.get("shadow_color").color();
                    let tint = node.num("shadow_tint", 0.).clamp(0., 1.);
                    let behind = Area {
                        x: inner.x + by,
                        y: inner.y + by,
                        ..inner
                    };
                    let paint = Paint::Text {
                        shaped: shaped.clone(),
                        color: if tint > 0. {
                            color
                        } else {
                            shade.unwrap_or([0., 0., 0., 0.65])
                        },
                        scale,
                        shade: if tint > 0. {
                            Shade::Darker(tint)
                        } else {
                            Shade::Flat
                        },
                    };
                    push(behind, 0., paint);
                }
                push(
                    inner,
                    0.,
                    Paint::Text {
                        shaped,
                        color,
                        scale,
                        shade: Shade::Own,
                    },
                );
            } else {
                self.mark_input(i, style, inner, opacity, scale, out);
            }
        }
        let node = &self.nodes[i];
        if self.keyboard && self.focus == Some(node.key) {
            let width = node.num("ring_width", 2.) * scale;
            if width > 0. {
                // Around stepped corners it lies close, on the same pixels.
                let (grow, radius) = if radius < 0. {
                    (width.round(), radius)
                } else {
                    (2. * scale + width, radius + 2. * scale + width)
                };
                out.push(Mark {
                    area: Area {
                        x: area.x - grow,
                        y: area.y - grow,
                        w: area.w + 2. * grow,
                        h: area.h + 2. * grow,
                    },
                    radius,
                    opacity,
                    clip,
                    clip_radius,
                    turn,
                    clip_turn,
                    blend,
                    paint: Paint::Fill {
                        a: [0.; 4],
                        b: [0.; 4],
                        angle: 0.,
                        border: width,
                        border_color: node.look.ring,
                        dash: 0.,
                    },
                });
            }
        }
    }

    fn mark_input(
        &mut self,
        i: usize,
        style: TextStyle,
        inner: Area,
        opacity: f32,
        scale: f32,
        out: &mut Vec<Mark>,
    ) {
        let page = self.page(i);
        let content = self.content(i);
        let shift = if page.is_some() {
            0.
        } else {
            self.shift(i) * scale
        };
        let node = &self.nodes[i];
        let focused = self.focus == Some(node.key);
        let color = node.look.color;
        let faint = [color[0], color[1], color[2], color[3] * 0.55];
        let placeholder = said(&self.words, node, node.get("placeholder"));
        let empty = style.text.is_empty();
        let shown = TextStyle {
            text: if empty {
                placeholder
            } else {
                style.text.clone()
            },
            ..style.clone()
        };
        let shaped = match page {
            Some(page) if !empty => page,
            _ => self.texts.shape(&shown, None),
        };
        let lines = self.nodes[i].yes("lines");
        let dpi = scale / self.nodes[i].scale.max(0.01);
        let own = self.nodes[i].clip;
        let (turn, blend) = (self.nodes[i].turn, self.nodes[i].blend);
        let same = turn == self.nodes[i].clip_turn;
        let turn = turn.placed(dpi, [0.; 2]);
        let clip = Area {
            x: own.x * dpi,
            y: own.y * dpi,
            w: own.w * dpi,
            h: own.h * dpi,
        };
        let clip = if same { clip.cut(&inner) } else { inner };
        let top = match lines {
            true => inner.y,
            false => inner.y + (inner.h - shaped.size[1] * scale) / 2.,
        };
        let mut push = |area, paint| {
            out.push(Mark {
                area,
                radius: 0.,
                opacity,
                clip,
                clip_radius: 0.,
                turn,
                clip_turn: turn,
                blend,
                paint,
            });
        };
        let bar = |x: f32, w: f32| Area {
            x: inner.x + x * scale - shift,
            y: top,
            w,
            h: shaped.size[1] * scale,
        };
        let solid = |c: Rgba| Paint::Fill {
            a: c,
            b: c,
            angle: 0.,
            border: 0.,
            border_color: [0.; 4],
            dash: 0.,
        };
        let (a, b) = self.selection(&style.text);
        let line = shaped.buffer.metrics().line_height * scale;
        if focused && lines && !empty {
            let tint = [color[0], color[1], color[2], 0.22];
            let (a, b) = self.selection(&content);
            for [x, y, w] in shaped.covered(&content, a, b) {
                let area = Area {
                    x: inner.x + x * scale,
                    y: top + y * scale,
                    w: w * scale,
                    h: line,
                };
                push(area, solid(tint));
            }
        } else if focused && a < b {
            let (x, end) = (shaped.caret(a), shaped.caret(b));
            let tint = [color[0], color[1], color[2], 0.22];
            push(bar(x, (end - x) * scale), solid(tint));
        }
        push(
            Area {
                x: inner.x - shift,
                y: top,
                ..inner
            },
            Paint::Text {
                shade: Shade::Own,
                shaped: shaped.clone(),
                color: if empty { faint } else { color },
                scale,
            },
        );
        if focused && lines && !empty {
            let caret = content.floor_char_boundary(self.caret.min(content.len()));
            let [x, y] = shaped.place(&content, caret);
            let area = Area {
                x: inner.x + x * scale,
                y: top + y * scale,
                w: (1.5 * scale).max(1.),
                h: line,
            };
            push(area, solid(color));
        } else if focused {
            let caret = style
                .text
                .floor_char_boundary(self.caret.min(style.text.len()));
            let x = if empty { 0. } else { shaped.caret(caret) };
            push(bar(x, (1.5 * scale).max(1.)), solid(color));
        }
    }
}

impl Build<'_> {
    fn element(&mut self, el: &Element, parent: Option<usize>, key: Key, depth: usize) {
        if self.ui.nodes.len() >= NODES || depth > DEPTH {
            self.ui.problem = Some("This theme draws too many elements.".into());
            return;
        }
        let index = self.ui.nodes.len();
        let above = parent.map(|p| self.ui.nodes[p].disabled);
        self.ui.nodes.push(Node {
            at: el.at.byte,
            calls: self.calls.clone(),
            sets: Vec::new(),
            key,
            kind: el.kind,
            parent,
            children: Vec::new(),
            props: HashMap::new(),
            handlers: Vec::new(),
            bind: None,
            text: None,
            look: Look {
                color: [1.; 4],
                size: 14.,
                weight: 400.,
                font: "".into(),
                ring: [1.; 4],
                pixel: 0.,
                flow: 0.,
            },
            area: Area {
                x: 0.,
                y: 0.,
                w: 0.,
                h: 0.,
            },
            clip: Area {
                x: 0.,
                y: 0.,
                w: 0.,
                h: 0.,
            },
            turn: Turn::NONE,
            clip_turn: Turn::NONE,
            blend: Blend::Normal,
            scale: 1.,
            shown: true,
            disabled: above.unwrap_or(false),
            fresh: false,
            fade: 1.,
        });
        if let Some(p) = parent {
            self.ui.nodes[p].children.push(index);
        }
        let ui = &self.ui;
        let carries = || el.items.iter().any(|i| matches!(i, Item::On("carry", _)));
        let local = [
            ("hover", ui.over.contains(&key) || ui.posed == Some(key)),
            (
                "pressed",
                ui.pressed == Some(key) && (ui.over.contains(&key) || carries()),
            ),
            (
                "focus",
                ui.focus == Some(key) && (ui.keyboard || el.kind == "input"),
            ),
            ("primed", ui.primed == Some(key)),
        ];
        let scope = self.env.len();
        self.env
            .extend(local.map(|(n, v)| (Name::from(n), Value::Bool(v))));
        // Properties first, so children see their parent's disabled state.
        let mut motion = Vec::new();
        self.props(&el.items, index, &mut motion);
        self.ui.nodes[index].disabled |= self.ui.nodes[index].yes("disabled");
        self.animate(index, key, motion);
        self.env.truncate(scope + local.len());
        self.children(&el.items, index, key, depth);
        self.env.truncate(scope);
    }

    fn props(&mut self, items: &[Item], node: usize, motion: &mut Vec<Change>) {
        let scope = self.env.len();
        for item in items {
            match item {
                Item::Prop("bind", Expr::Name(name, _), _) => {
                    self.ui.nodes[node].bind = Some(name.clone());
                }
                Item::Prop(name, e, at) => {
                    let v = self.ui.eval(e, &self.env);
                    if self.ui.watched {
                        self.ui.nodes[node].sets.push((name, at.byte));
                    }
                    self.ui.nodes[node].props.insert(name, v);
                }
                Item::If(test, yes, no) => {
                    let yes = self.ui.eval(test, &self.env).truthy().then_some(yes);
                    self.props(yes.unwrap_or(no), node, motion);
                }
                Item::Let(name, e) => {
                    let v = self.ui.eval(e, &self.env);
                    self.env.push((name.clone(), v));
                }
                Item::On(event, actions) => {
                    let env = self.env.clone();
                    self.ui.nodes[node]
                        .handlers
                        .push((event, actions.clone(), env));
                }
                Item::Enter(timing, props) => {
                    for (name, e) in props {
                        let v = self.ui.eval(e, &self.env);
                        motion.push((name, *timing, Some(v)));
                    }
                }
                Item::Animate(names, timing) => {
                    motion.extend(names.iter().map(|n| (*n, *timing, None)));
                }
                Item::Node(_) | Item::Part(..) | Item::Each(..) => {}
            }
        }
        self.env.truncate(scope);
    }

    fn animate(&mut self, node: usize, key: Key, changes: Vec<Change>) {
        let ui = &mut *self.ui;
        let frame = ui.frame;
        let fresh = !ui.keep.contains_key(&key);
        ui.nodes[node].fresh = fresh;
        let within = ui.nodes[node].parent.is_none_or(|p| ui.nodes[p].fresh);
        let keep = ui.keep.entry(key).or_default();
        keep.frame = frame;
        // What says itself how it comes in does that alone.
        if fresh && !within && changes.iter().all(|c| c.2.is_none()) {
            keep.born = Some(ui.now);
        }
        let quick = |t: Timing| Timing {
            ms: if ui.calm { 0. } else { t.ms },
            ..t
        };
        // Entrances only apply to new elements, before ongoing transitions.
        for (name, timing, from) in &changes {
            let props = &mut ui.nodes[node].props;
            let to = match props.get(name) {
                Some(v) => v.clone(),
                None => match *name {
                    "opacity" | "scale" => Value::Num(1.),
                    "x" | "y" | "rotate" | "glow" => Value::Num(0.),
                    _ => continue,
                },
            };
            if let Some(from) = from {
                if fresh && blends(from, &to) {
                    keep.motions.insert(
                        name,
                        Motion {
                            from: from.clone(),
                            to: to.clone(),
                            start: ui.now,
                            timing: quick(*timing),
                        },
                    );
                }
                if changes.iter().any(|c| c.0 == *name && c.2.is_none()) {
                    continue;
                }
            }
            let motion = keep.motions.entry(name).or_insert_with(|| Motion {
                from: to.clone(),
                to: to.clone(),
                start: f64::MIN,
                timing: quick(*timing),
            });
            if motion.to != to {
                let (current, _) = motion.at(ui.now);
                let from = if blends(&current, &to) {
                    current
                } else {
                    to.clone()
                };
                *motion = Motion {
                    from,
                    to,
                    start: ui.now,
                    timing: quick(*timing),
                };
            }
            let (value, done) = motion.at(ui.now);
            ui.moving |= !done;
            props.insert(name, value);
        }
    }

    fn children(&mut self, items: &[Item], node: usize, key: Key, depth: usize) {
        let scope = self.env.len();
        for (i, item) in items.iter().enumerate() {
            let child = |extra: u64| {
                let mut h = DefaultHasher::new();
                (key, i, extra).hash(&mut h);
                h.finish()
            };
            match item {
                Item::Node(el) => self.element(el, Some(node), child(0), depth + 1),
                Item::Part(name, args, at) => {
                    let args: Vec<_> = args.iter().map(|e| self.ui.eval(e, &self.env)).collect();
                    let theme = self.ui.theme.clone();
                    let Some(part) = theme.file.parts.iter().find(|p| p.name == *name) else {
                        continue;
                    };
                    if depth >= DEPTH {
                        self.ui.problem = Some("A part of this theme uses itself.".into());
                        return;
                    }
                    // Parts only see their own values and the theme's globals.
                    let outer = std::mem::take(&mut self.env);
                    self.env = part.params.iter().cloned().zip(args).collect();
                    let mut calls = self.calls.to_vec();
                    calls.push((at.byte, child(0)));
                    let calls = std::mem::replace(&mut self.calls, Rc::new(calls));
                    self.children(&part.items, node, child(0), depth + 1);
                    self.calls = calls;
                    self.env = outer;
                }
                Item::If(test, yes, no) => {
                    let yes = self.ui.eval(test, &self.env).truthy().then_some(yes);
                    let side = u64::from(yes.is_some());
                    self.children(yes.unwrap_or(no), node, child(side), depth);
                }
                Item::Each(name, list, body, _) => {
                    let list = self.ui.eval(list, &self.env);
                    for (n, entry) in list.list().iter().enumerate() {
                        // Follow an entry by its id when the list changes.
                        let mut h = DefaultHasher::new();
                        match entry.field("id") {
                            Value::Null => n.hash(&mut h),
                            id => id.text().hash(&mut h),
                        }
                        let at = self.env.len();
                        self.env.push((name.clone(), entry.clone()));
                        self.env.push(("index".into(), (n as f64).into()));
                        self.children(body, node, child(h.finish()), depth);
                        self.env.truncate(at);
                        if self.ui.nodes.len() >= NODES {
                            break;
                        }
                    }
                }
                Item::Let(name, e) => {
                    let v = self.ui.eval(e, &self.env);
                    self.env.push((name.clone(), v));
                }
                _ => {}
            }
        }
        self.env.truncate(scope);
    }
}
type Change = (&'static str, Timing, Option<Value>);

/// Top, right, bottom and left, from one, two or four numbers.
/// Text in the player's language, unless it belongs to somebody.
fn said(words: &Option<Rc<Words>>, node: &Node, text: &Value) -> Name {
    let text = text.text();
    match words {
        Some(words) if !node.yes("own") => words.say(&text),
        _ => text,
    }
}
/// The words of a list of runs.
fn joined(all: &Value) -> Name {
    let words: String = all
        .list()
        .iter()
        .map(|r| r.field("text").text().to_string())
        .collect();
    words.into()
}
/// How the runs of a text look, up to where the text was cut.
fn runs(all: &Value, text: &str, names: Option<[f32; 4]>) -> Rc<[Run]> {
    let mut end = 0;
    let run = |r: &Value| {
        end = (end + r.field("text").text().len()).min(text.len());
        let name = r.field("name").truthy();
        let color = r.field("color").color().or(names.filter(|_| name));
        Run {
            end,
            color: color.map(|c| c.map(|n| (n * 255.).round() as u8)),
            name,
            bold: r.field("bold").truthy(),
            struck: r.field("struck").truthy(),
            under: r.field("under").truthy(),
            slanted: r.field("slanted").truthy(),
        }
    };
    all.list().iter().map(run).collect()
}

fn sides(v: &Value) -> [f32; 4] {
    let n = |v: &Value| v.num().unwrap_or(0.) as f32;
    match v.list() {
        [] => [n(v); 4],
        [y, x] => [n(y), n(x), n(y), n(x)],
        [t, r, b, l] => [n(t), n(r), n(b), n(l)],
        [all, ..] => [n(all); 4],
    }
}
fn pad(node: &Node) -> [f32; 4] {
    sides(node.get("padding"))
}

fn layout_style(node: &Node, reveal: bool) -> taffy::Style {
    use taffy::prelude as t;
    let dim = |p: &str| match node.get(p) {
        Value::Num(n) => Dimension::length(*n as f32),
        Value::Percent(n) => Dimension::percent(*n as f32 / 100.),
        _ => Dimension::auto(),
    };
    let edge = |p: &str| match node.get(p) {
        Value::Num(n) => LengthPercentageAuto::length(*n as f32),
        Value::Percent(n) => LengthPercentageAuto::percent(*n as f32 / 100.),
        _ => LengthPercentageAuto::auto(),
    };
    let align = |p: &str| match &*node.get(p).text() {
        "start" => Some(t::AlignItems::FlexStart),
        "center" => Some(t::AlignItems::Center),
        "end" => Some(t::AlignItems::FlexEnd),
        "stretch" => Some(t::AlignItems::Stretch),
        _ => None,
    };
    let four = |v: [f32; 4]| Rect {
        top: v[0],
        right: v[1],
        bottom: v[2],
        left: v[3],
    };
    let mut least = Size {
        width: dim("min_width"),
        height: dim("min_height"),
    };
    // Text gives way before it pushes its neighbors out.
    if least.width.is_auto() && matches!(node.kind, "text" | "input") {
        least.width = Dimension::length(0.);
    }
    let gap = match node.get("gap").list() {
        [y, x] => [x, y].map(|v| v.num().unwrap_or(0.) as f32),
        _ => [node.num("gap", 0.); 2],
    };
    let scroll = node.yes("scroll");
    taffy::Style {
        display: if node.yes("hidden") && !reveal {
            t::Display::None
        } else {
            t::Display::Flex
        },
        position: if node.yes("absolute") {
            t::Position::Absolute
        } else {
            t::Position::Relative
        },
        overflow: taffy::Point {
            x: taffy::Overflow::Visible,
            y: if scroll {
                taffy::Overflow::Hidden
            } else {
                taffy::Overflow::Visible
            },
        },
        inset: Rect {
            left: edge("left"),
            right: edge("right"),
            top: edge("top"),
            bottom: edge("bottom"),
        },
        size: if node.parent.is_none() {
            Size {
                width: Dimension::percent(1.),
                height: Dimension::percent(1.),
            }
        } else {
            Size {
                width: dim("width"),
                height: dim("height"),
            }
        },
        min_size: least,
        max_size: Size {
            width: dim("max_width"),
            height: dim("max_height"),
        },
        aspect_ratio: node.get("aspect").num().map(|n| n as f32),
        margin: match node.get("margin") {
            Value::Text(_) => Rect::auto(),
            v => four(sides(v)).map(LengthPercentageAuto::from_length),
        },
        padding: four(pad(node)).map(LengthPercentage::from_length),
        gap: Size {
            width: LengthPercentage::length(gap[0]),
            height: LengthPercentage::length(gap[1]),
        },
        flex_direction: if node.kind == "row" {
            t::FlexDirection::Row
        } else {
            t::FlexDirection::Column
        },
        flex_wrap: if node.yes("wrap") && node.kind != "text" {
            t::FlexWrap::Wrap
        } else {
            t::FlexWrap::NoWrap
        },
        flex_grow: node.num("grow", 0.).max(0.),
        flex_shrink: match node.get("shrink") {
            Value::Num(n) => n.max(0.) as f32,
            // Fixed sizes stay fixed unless a theme says otherwise.
            _ if node.kind == "text" || node.num("grow", 0.) > 0. => 1.,
            // A list that may be shorter than what is in it.
            _ if scroll && !dim("min_height").is_auto() => 1.,
            _ => 0.,
        },
        flex_basis: if node.num("grow", 0.) > 0. {
            Dimension::length(0.)
        } else {
            Dimension::auto()
        },
        align_items: align("align"),
        align_self: align("self"),
        justify_content: match &*node.get("justify").text() {
            "center" => Some(t::JustifyContent::Center),
            "end" => Some(t::JustifyContent::FlexEnd),
            "between" => Some(t::JustifyContent::SpaceBetween),
            _ => None,
        },
        ..Default::default()
    }
}

#[test]
fn things_from_a_list_can_be_carried() {
    let source = r##"theme { api: 1  name: "Carried" }
state said = ""
screen main {
  each item in pack(things, 2) {
    box { absolute: true  left: item.x * 100  top: item.y * 100  width: item.wide * 100  height: item.high * 100
      label: item.id  on carry { set said = item.id + " to " + over } } }
}"##;
    let contract = syntax::Contract {
        data: &["things"],
        actions: &[],
    };
    let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
    let theme = Theme::from_source(source, none, contract, None).unwrap();
    let thing = |(id, wide, high): (&str, f64, f64)| {
        Value::map([
            ("id", id.into()),
            ("wide", wide.into()),
            ("high", high.into()),
        ])
    };
    let things = [("a", 1., 1.), ("b", 2., 2.), ("c", 1., 1.)];
    let things = things.into_iter().map(thing).collect();
    let data = BTreeMap::from([("things".to_string(), things)]);
    let mut ui = Ui::new(Rc::new(theme), "main", data, &BTreeMap::new());
    ui.update(0., [400.; 2]);
    // The small one fills the gap that the large one left.
    let places: Vec<_> = { ui.controls().into_iter() }
        .map(|c| (c.0, c.2.x, c.2.y))
        .collect();
    let at = |id: &str, x, y| (id.to_string(), x, y);
    assert_eq!(
        places,
        [at("a", 0., 0.), at("b", 0., 100.), at("c", 100., 0.)]
    );
    ui.pointer_moved(Some([50., 50.]));
    ui.pointer_down();
    ui.pointer_moved(Some([60., 50.]));
    assert_eq!(&*ui.state("said").text(), "");
    ui.pointer_moved(Some([150., 50.]));
    assert_eq!(&*ui.state("said").text(), "a to 2");
    // Not again until the pointer went further.
    ui.pointer_moved(Some([150., 60.]));
    ui.pointer_moved(Some([150., 120.]));
    assert_eq!(&*ui.state("said").text(), "a to 1");
    ui.pointer_up();
    ui.press(Press::Left { select: false });
    assert_eq!(&*ui.state("said").text(), "a to 1");
    ui.press(Press::Tab { back: false });
    ui.press(Press::Left { select: false });
    assert_eq!(&*ui.state("said").text(), "b to 0");
}

#[test]
fn rotated_things_are_hit_where_they_show() {
    let source = r##"theme { api: 1  name: "Turned" }
state at = 0
screen main {
  box { absolute: true  left: 100  top: 100  width: 200  height: 20  rotate: 90
    box { width: 100%  height: 100%  clip: true  fill: #ffffff  label: "Slide"  on slide { set at = at } } }
}"##;
    let contract = syntax::Contract {
        data: &[],
        actions: &[],
    };
    let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
    let theme = Theme::from_source(source, none, contract, None).unwrap();
    let mut ui = Ui::new(Rc::new(theme), "main", BTreeMap::new(), &BTreeMap::new());
    ui.update(0., [400.; 2]);
    // It stands upright around 200, 110 now.
    assert!(!ui.covers([120., 110.]) && ui.covers([200., 20.]));
    ui.pointer_moved(Some([200., 60.]));
    ui.pointer_down();
    assert!((ui.state("at").num().unwrap() - 0.25).abs() < 0.01);
    // A page that is moved and made larger keeps the same turn.
    let turn = Turn::about(30., &ui.nodes[1].area);
    let [x, y] = turn.of([5., 7.]);
    let there = turn.placed(2., [40., 50.]).of([50., 64.]);
    assert!((there[0] - x * 2. - 40.).abs() < 0.01 && (there[1] - y * 2. - 50.).abs() < 0.01);
}

#[test]
fn a_page_can_be_heard_and_walked_with_arrows() {
    let source = r##"theme { api: 1  name: "Heard" }
state at = 0.5
state name = "Bird"
screen main { column {
  text { text: "Sound" }
  row { gap: 10
    row { width: 50  height: 20  on click { set at = 0 }  text { text: "Off" } }
    row { width: 50  height: 20  label: "Loud, please"  on click { set at = 1 }  text { text: "Loud" } }
  }
  input { bind: name  label: "Your name"  width: 110  height: 20 }
} }"##;
    let contract = syntax::Contract {
        data: &[],
        actions: &[],
    };
    let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
    let theme = Theme::from_source(source, none, contract, None).unwrap();
    let mut ui = Ui::new(Rc::new(theme), "main", BTreeMap::new(), &BTreeMap::new());
    ui.update(0., [400.; 2]);
    let said: Vec<_> = ui.spoken().iter().map(Spoken::aloud).collect();
    assert_eq!(
        said,
        [
            "Sound",
            "Off, button",
            "Loud, please, button",
            "Your name, Bird, text field"
        ]
    );
    let now = |ui: &Ui| ui.touched_spoken().map(|s| s.words).unwrap_or_default();
    ui.press(Press::Tab { back: false });
    assert_eq!(now(&ui), "Off");
    ui.press(Press::Right { select: false });
    assert_eq!(now(&ui), "Loud, please");
    ui.press(Press::Down);
    assert_eq!(now(&ui), "Your name");
}

#[test]
fn everything_flows_in_out_and_to_its_place() {
    let source = r##"theme { api: 1  name: "Flowing" }
state open = false
state wide = 100
screen main {
  flow: 100  fill: #000000
  column {
    width: wide  fill: #111111
    if open { box { height: 40  fill: #ff0000  label: "New"  on click { set open = false } } }
    box { height: 20  fill: #00ff00  label: "Below"  on click { set open = true } }
    box { absolute: true  left: wide / 2  top: 0  width: 5  height: 5  fill: #0000ff }
  }
}"##;
    let contract = syntax::Contract {
        data: &[],
        actions: &[],
    };
    let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
    let theme = Rc::new(Theme::from_source(source, none, contract, None).unwrap());
    let start = || {
        let mut ui = Ui::new(theme.clone(), "main", BTreeMap::new(), &BTreeMap::new());
        ui.update(0., [400.; 2]);
        assert!(!ui.moving(), "the first picture stands still");
        ui
    };
    let red = |ui: &mut Ui| {
        let marks = ui.paint(1.).into_iter();
        let mut red =
            marks.filter(|m| matches!(&m.paint, Paint::Fill { a, .. } if a[0] == 1. && a[1] == 0.));
        red.next().map(|m| m.opacity)
    };
    let below = |ui: &Ui| {
        let all = ui.controls();
        all.iter().find(|c| c.0 == "Below").unwrap().2.y
    };
    let mut ui = start();
    ui.set_state("open", true.into());
    ui.update(1., [400.; 2]);
    assert!(ui.moving() && below(&ui) == 0. && red(&mut ui).is_none());
    ui.update(1.04, [400.; 2]);
    assert!((1. ..39.).contains(&below(&ui)));
    assert!((0.1..0.9).contains(&red(&mut ui).unwrap()));
    ui.update(1.2, [400.; 2]);
    assert!(!ui.moving() && below(&ui) == 40. && red(&mut ui) == Some(1.));
    // What goes away still shows for a moment, but can't be pressed.
    ui.set_state("open", false.into());
    ui.update(2., [400.; 2]);
    ui.update(2.03, [400.; 2]);
    assert!((0.1..0.9).contains(&red(&mut ui).unwrap()));
    assert!(!ui.controls().iter().any(|c| c.0 == "New"));
    ui.update(2.2, [400.; 2]);
    assert!(!ui.moving() && below(&ui) == 0. && red(&mut ui).is_none());
    // A window that is being resized takes everything along at once.
    ui.set_state("open", true.into());
    ui.update(3., [500.; 2]);
    assert_eq!(below(&ui), 40.);
    // Its size flows too.
    ui.update(3.5, [500.; 2]);
    ui.set_state("wide", 200f64.into());
    ui.update(4., [500.; 2]);
    ui.update(4.03, [500.; 2]);
    let w = ui.controls()[0].2.w;
    assert!((101. ..199.).contains(&w), "{w}");
    // Reduced motion does without.
    let mut ui = start();
    ui.calm = true;
    ui.set_state("open", true.into());
    ui.update(1., [400.; 2]);
    assert!(!ui.moving() && below(&ui) == 40. && red(&mut ui) == Some(1.));
    ui.set_state("open", false.into());
    ui.update(2., [400.; 2]);
    assert!(!ui.moving() && red(&mut ui).is_none());
}

#[test]
fn a_menu_closes_with_a_click_elsewhere() {
    let source = r##"theme { api: 1  name: "Menus" }
state pop = ""
state played = 0
state seen = 0
screen main {
  row { absolute: true  left: 0  top: 0  width: 40  height: 40  label: "Play"  on click { set played = played + 1 } }
  row { absolute: true  left: 50  top: 0  width: 40  height: 40  label: "Ways"  on click { set pop = "ways" } }
  row { absolute: true  left: 100  top: 0  width: 40  height: 40  label: "Profiles"  on click { set pop = pop == "profiles" ? "" : "profiles" } }
  if pop != "" {
    column {
      absolute: true  left: 0  top: 100  width: 200  max_height: 120  modal: true  on outside { set pop = "" }
      column { scroll: true  min_height: 0  bind: seen  each n in range(20) { row { height: 30  shrink: 0  label: "Entry " + n  on click { set pop = "" } } } }
    }
  }
}"##;
    let none = |_: &str| Err(std::io::ErrorKind::NotFound.into());
    let contract = syntax::Contract {
        data: &[],
        actions: &[],
    };
    let theme = Theme::from_source(source, none, contract, None).unwrap();
    let mut ui = Ui::new(Rc::new(theme), "main", BTreeMap::new(), &BTreeMap::new());
    ui.update(0., [400.; 2]);
    let mut now = 0.;
    let mut click = |ui: &mut Ui, at: [f32; 2]| {
        ui.pointer_moved(Some(at));
        ui.pointer_down();
        now += 1.;
        ui.update(now, [400.; 2]);
        ui.pointer_up();
        now += 1.;
        ui.update(now, [400.; 2]);
        ui.state("pop").text().to_string()
    };
    let [play, ways, profiles, nothing] = [[20., 20.], [70., 20.], [120., 20.], [300., 300.]];
    assert_eq!(click(&mut ui, ways), "ways");
    assert_eq!(click(&mut ui, ways), "", "The same button closes it");
    assert_eq!(click(&mut ui, profiles), "profiles");
    assert_eq!(click(&mut ui, profiles), "", "So does one that switches");
    click(&mut ui, ways);
    assert_eq!(
        click(&mut ui, profiles),
        "profiles",
        "Another one opens its own"
    );
    assert_eq!(click(&mut ui, nothing), "");
    click(&mut ui, ways);
    assert_eq!(click(&mut ui, play), "");
    assert_eq!(ui.state("played").num(), Some(1.), "One click is enough");
    // Its list is longer than it, so it scrolls.
    click(&mut ui, ways);
    ui.pointer_moved(Some([20., 150.]));
    ui.wheel(0., 5000.);
    ui.update(100., [400.; 2]);
    let last = ui
        .controls()
        .into_iter()
        .find(|c| c.0 == "Entry 19")
        .unwrap()
        .2;
    assert!(last.y + last.h <= 221., "{last:?}");
}
