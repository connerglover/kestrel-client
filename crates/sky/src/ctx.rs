//! What a plugin works with, and what it answers.
use crate::{
    Settings,
    facts::Facts,
    keep::{Keep, Tally},
    net::Net,
    prices::Prices,
    seen::{Being, Cell, Place, Seen, World, middle},
    text,
};
use kestrel_plugins::{Row, live};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const GOOD: u32 = 0x55ff55;
pub const WARN: u32 = 0xffaa00;
pub const BAD: u32 = 0xff5555;
pub const BLUE: u32 = 0x55aaff;
pub const PURPLE: u32 = 0xcc66ff;
pub const GRAY: u32 = 0xaaaaaa;
pub const WHITE: u32 = 0xffffff;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// The edges of a box, from its lowest to its highest corner, and how full its sides are.
    Cube([Place; 2], f32),
    /// The same around a creature, wherever it moves.
    Around(u32, f32),
    Path(Vec<Place>),
    /// Flat on the ground, with this radius.
    Ring(Place, f32),
    /// Text that is as large on the screen however far away it is.
    Label(Place, String),
    /// Light that goes up from there.
    Beam(Place),
    /// From the crosshair to there.
    Pointer(Place),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    /// Red, green and blue.
    pub color: u32,
    /// Also where something stands in front of it.
    pub through: bool,
}
/// How a slot of the open menu or of the player's things looks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    /// As the game counts them: the player's from 0 and the menu's from 300.
    pub at: usize,
    /// Behind the thing, with how strong it is in the highest byte.
    pub back: u32,
    /// In the upper left corner.
    pub text: String,
    pub color: u32,
    /// In the lower left corner.
    pub low: String,
    /// The thing itself doesn't show.
    pub hidden: bool,
}
/// Large letters over the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub text: String,
    pub color: u32,
    /// The game's own name of a sound, or empty.
    pub sound: String,
}
/// A line below what an item says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    pub color: u32,
}
/// What the game should show. It takes the lists that happen once.
#[derive(Debug, Default)]
pub struct Shown {
    pub marks: Vec<Mark>,
    pub slots: Vec<Slot>,
    pub alerts: Vec<Alert>,
    /// Lines for the chat that only the player sees.
    pub notes: Vec<String>,
    /// What the player asked for with a button, such as /warp hub.
    pub commands: Vec<String>,
    pub copy: Option<String>,
    /// Creatures to leave out.
    pub hidden: BTreeSet<u32>,
    /// Kinds of particles to leave out.
    pub quiet: BTreeSet<String>,
    /// How the player's own things look, by their uuid.
    pub looks: BTreeMap<String, Look>,
    /// The mouse doesn't turn the player.
    pub locked: bool,
    /// In place of the click that was just stopped, put these two in each other's place: a slot
    /// and one of the hotbar.
    pub swap: Option<(usize, usize)>,
    /// A color over the whole picture, with how strong it is in the highest byte.
    pub tint: u32,
    /// Lines of the item under the mouse that don't show, because a plugin says them shorter.
    pub cut: BTreeSet<usize>,
    /// Pictures that plugins draw themselves, each in a square from 0 to 1.
    pub paints: BTreeMap<&'static str, Vec<Paint>>,
    /// The pointer stays where it is from one menu to the next.
    pub still: bool,
    /// The left button counts as the middle one in the server's menus.
    pub clone: bool,
    /// The wardrobe shows each set on the player.
    pub dress: bool,
    /// How large tooltips are, and whether the wheel rolls through long ones.
    pub tips: Option<(f32, bool)>,
    /// The plugin whose screen should open, because the player pressed a key for it.
    pub open: Option<&'static str>,
}
/// Something in a picture. Colors have how strong they are in the highest byte.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// From its upper left corner, how wide and how high.
    Fill([f32; 4], u32),
    /// Around this place, as high as the number says.
    Text([f32; 2], f32, String, u32),
    /// The face of a player at a place, and where it looks in degrees.
    Face(String, [f32; 2], f32, f32),
}
/// How something looks only for this player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub name: String,
    pub color: Option<u32>,
    /// Another item's picture.
    pub kind: String,
    /// The picture of a head, if it looks like one.
    pub skin: String,
    pub shines: Option<bool>,
    /// Pattern and material of an armor trim.
    pub trim: Option<(&'static str, &'static str)>,
}
#[derive(Debug, Default)]
pub(crate) struct Out {
    pub shown: Shown,
    /// Lines that a plugin shows in its own way.
    pub lines: BTreeSet<String>,
    /// Which settings had their key down.
    down: BTreeSet<(&'static str, &'static str)>,
    /// When a plugin said something last, so that nothing is said again and again.
    said: BTreeMap<String, f64>,
}

pub struct Ctx<'a> {
    pub(crate) id: &'static str,
    pub now: f64,
    pub seen: &'a Seen,
    pub(crate) set: &'a BTreeMap<String, Value>,
    pub(crate) all: &'a Settings,
    pub facts: &'a Facts,
    pub prices: &'a Prices,
    pub(crate) keep: &'a mut Keep,
    pub(crate) out: &'a mut Out,
    pub(crate) net: &'a mut Net,
    pub(crate) rooms: &'a crate::rooms::Rooms,
    pub world: &'a dyn World,
}
impl Ctx<'_> {
    pub fn on(&self, setting: &str) -> bool {
        debug_assert!(
            self.set.contains_key(setting) || cfg!(test),
            "{} {setting}",
            self.id
        );
        self.set.get(setting) == Some(&Value::Bool(true))
    }
    pub fn num(&self, setting: &str) -> f64 {
        self.set.get(setting).and_then(Value::as_f64).unwrap_or(0.)
    }
    pub fn word(&self, setting: &str) -> &str {
        self.set.get(setting).and_then(Value::as_str).unwrap_or("")
    }
    pub fn color(&self, setting: &str) -> u32 {
        kestrel_plugins::about::color(self.word(setting)).unwrap_or(WHITE)
    }
    /// Whether another plugin is on and has this set.
    pub fn other(&self, plugin: &str, setting: &str) -> bool {
        let set = self.all.get(plugin);
        set.is_some_and(|s| s.get(setting) == Some(&Value::Bool(true)))
    }
    pub fn down(&self, setting: &str) -> bool {
        let key = self.num(setting) as i32;
        key != 0 && self.seen.keys.contains(&key)
    }
    /// The key of this setting just went down.
    pub fn hit(&mut self, setting: &'static str) -> bool {
        let one = (self.id, setting);
        if !self.down(setting) {
            self.out.down.remove(&one);
            return false;
        }
        self.out.down.insert(one)
    }

    pub fn alert(&mut self, text: impl Into<String>, color: u32) {
        self.alert_with(text, color, "block.note_block.pling");
    }
    pub fn alert_with(&mut self, text: impl Into<String>, color: u32, sound: &str) {
        let sound = sound.into();
        self.out.shown.alerts.push(Alert {
            text: text.into(),
            color,
            sound,
        });
    }
    /// Once in so many seconds.
    pub fn alert_every(&mut self, seconds: f64, text: &str, color: u32) {
        if self.once(text, seconds) {
            self.alert(text, color);
        }
    }
    /// True unless it was asked for the same thing less than so many seconds ago.
    pub fn once(&mut self, what: &str, seconds: f64) -> bool {
        let key = format!("{} {what}", self.id);
        let new = self
            .out
            .said
            .get(&key)
            .is_none_or(|at| self.now - at >= seconds);
        if new {
            self.out.said.insert(key, self.now);
        }
        new
    }
    /// A line in the chat that only the player sees.
    pub fn say(&mut self, text: impl Into<String>) {
        self.out.shown.notes.push(text.into());
    }
    /// Only for something the player pressed.
    pub fn run(&mut self, command: impl Into<String>) {
        self.out.shown.commands.push(command.into());
    }
    /// Open this plugin's own screen.
    pub fn open(&mut self) {
        self.out.shown.open = Some(self.id);
    }
    pub fn copy(&mut self, text: impl Into<String>) {
        self.out.shown.copy = Some(text.into());
    }
    pub fn cover(&mut self, line: &str) {
        self.out.lines.insert(line.trim().into());
    }

    pub fn mark(&mut self, shape: Shape, color: u32, through: bool) {
        self.out.shown.marks.push(Mark {
            shape,
            color,
            through,
        });
    }
    pub fn cube(&mut self, at: Cell, color: u32, through: bool) {
        let low = at.map(f64::from);
        self.mark(
            Shape::Cube([low, low.map(|n| n + 1.)], 0.25),
            color,
            through,
        );
    }
    pub fn label(&mut self, at: Place, text: impl Into<String>, color: u32) {
        self.mark(Shape::Label(at, text.into()), color, true);
    }
    /// A place to walk to, with its name.
    pub fn place(&mut self, at: Cell, name: &str, color: u32) {
        self.cube(at, color, true);
        self.mark(Shape::Beam(middle(at)), color, true);
        let [x, y, z] = middle(at);
        self.label([x, y + 1.2, z], name, color);
    }
    /// The next steps of a way that is walked from its first place to its last.
    pub fn route(&mut self, way: &[Cell], steps: usize) {
        let me = self.seen.me.at;
        let near = |i: &usize| crate::seen::far(middle(way[*i]), me);
        let Some(at) = (0..way.len()).min_by(|a, b| near(a).total_cmp(&near(b))) else {
            return;
        };
        let part = &way[at..way.len().min(at + steps + 1)];
        self.mark(
            Shape::Path(part.iter().map(|p| middle(*p)).collect()),
            GOOD,
            true,
        );
        for (i, at) in part.iter().enumerate().skip(1) {
            self.cube(*at, if i == 1 { GOOD } else { WARN }, true);
        }
    }
    /// This plugin's own picture, in a square from 0 to 1.
    pub fn draw(&mut self, paints: Vec<Paint>) {
        self.out.shown.paints.insert(self.id, paints);
    }
    /// How the player's own item with this uuid looks.
    pub fn look(&mut self, uuid: String, look: Look) {
        self.out.shown.looks.insert(uuid, look);
    }
    /// Around a creature that the player can see. It never shows through walls.
    pub fn around(&mut self, being: &Being, color: u32) {
        self.mark(Shape::Around(being.id, 0.15), color, false);
    }
    pub fn hide(&mut self, id: u32) {
        self.out.shown.hidden.insert(id);
    }

    /// How a slot looks. Several plugins can say something about the same one.
    pub fn slot(&mut self, at: usize) -> &mut Slot {
        let slots = &mut self.out.shown.slots;
        let i = slots.iter().position(|s| s.at == at).unwrap_or_else(|| {
            slots.push(Slot {
                at,
                color: WHITE,
                ..Slot::default()
            });
            slots.len() - 1
        });
        &mut slots[i]
    }
    pub fn paint(&mut self, at: usize, color: u32) {
        self.slot(at).back = 0xa000_0000 | color;
    }

    /// What one of it is worth, however it is sold.
    pub fn worth(&self, id: &str) -> Option<f64> {
        self.prices.worth(id)
    }
    /// How many the player has, on them and in everything that was opened before.
    pub fn owned(&self, id: &str) -> i64 {
        let pages = self.keep.read("sky_storage")["pages"].as_object();
        let kept: i64 = { pages.into_iter().flatten() }
            .flat_map(|p| p.1.as_array().into_iter().flatten())
            .filter(|t| t["id"] == id)
            .map(|t| t["n"].as_i64().unwrap_or(1))
            .sum();
        kept + self.seen.carried().get(id).copied().unwrap_or(0)
    }
    /// A place in what is kept, with room for names in it.
    pub fn room(&mut self, name: &str) -> &mut serde_json::Map<String, Value> {
        let one = self.kept_map().entry(name).or_insert(Value::Null);
        if !one.is_object() {
            *one = Value::Object(Default::default());
        }
        one.as_object_mut().expect("It was just made one.")
    }
    pub fn name(&self, id: &str) -> String {
        self.facts.name(id)
    }
    /// What this plugin keeps for the player's SkyBlock profile.
    pub fn kept(&mut self) -> &mut Value {
        self.keep.of(self.id)
    }
    /// The same, with room for names in it.
    pub fn kept_map(&mut self) -> &mut serde_json::Map<String, Value> {
        let all = self.kept();
        if !all.is_object() {
            *all = Value::Object(Default::default());
        }
        all.as_object_mut().expect("It was just made one.")
    }
    pub fn tally(&mut self) -> &mut Tally {
        self.keep.tally(self.id)
    }
    /// Count something that the player got.
    pub fn count(&mut self, id: &str, count: i64) {
        self.keep.count(self.id, id, count, self.now);
    }
    /// Count something that happened, such as a caught fish.
    pub fn times(&mut self, what: &str) {
        self.keep.times(self.id, what, self.now);
    }
    /// Coins that this plugin should count, or that were paid.
    pub fn coins(&mut self, coins: f64) {
        self.keep.coins(self.id, coins, self.now);
    }
}

/// A line on the HUD.
pub fn row(out: &mut Vec<Row>, label: &str, value: impl ToString) {
    tinted(out, None, label, value);
}
pub fn tinted(out: &mut Vec<Row>, tint: Option<i32>, label: &str, value: impl ToString) {
    out.push(Row::Text {
        label: label.into(),
        value: value.to_string(),
        unit: String::new(),
        tint,
    });
}
pub const GOOD_ROW: Option<i32> = Some(live::GOOD);
pub const WARN_ROW: Option<i32> = Some(live::WARN);
pub const BAD_ROW: Option<i32> = Some(live::BAD);
pub fn head(out: &mut Vec<Row>, names: &[&str]) {
    let all = names.iter().map(ToString::to_string).collect();
    out.push(Row::Cells {
        head: true,
        all,
        tint: None,
    });
}
pub fn cells(out: &mut Vec<Row>, tint: Option<i32>, values: Vec<String>) {
    out.push(Row::Cells {
        head: false,
        all: values,
        tint,
    });
}
pub fn button(out: &mut Vec<Row>, name: &str) {
    out.push(Row::Button {
        name: name.into(),
        main: false,
        ask: None,
    });
}
pub fn tab(out: &mut Vec<Row>, name: &str, on: bool) {
    out.push(Row::Tab {
        name: name.into(),
        on,
    });
}
/// A button at a place on a map, from 0 to 1 across and down.
pub fn spot(out: &mut Vec<Row>, name: &str, at: [f32; 2], on: bool) {
    out.push(Row::Spot {
        name: name.into(),
        at,
        on,
    });
}
pub fn field(out: &mut Vec<Row>, hint: &str, button: &str) {
    out.push(Row::Field {
        hint: hint.into(),
        button: button.into(),
    });
}
pub fn nothing(out: &mut Vec<Row>, text: &str) {
    out.push(Row::Nothing(text.into()));
}

impl Ctx<'_> {
    /// What the player got, the dearest first, and what that makes in an hour. The settings
    /// are `span`, which is this session or all time, and `lines`.
    pub fn tally_rows(&mut self, out: &mut Vec<Row>) {
        let whole = self.word("span") == "In total";
        let most = self.num("lines") as usize;
        self.tally_lines(out, whole, most, false);
    }
    pub fn tally_screen(&mut self, out: &mut Vec<Row>) {
        let whole = self.word("span") == "In total";
        self.tally_lines(out, whole, 200, true);
        out.push(Row::Button {
            name: "Start again".into(),
            main: false,
            ask: Some((
                "Start counting again?".into(),
                "What was counted so far is gone.".into(),
            )),
        });
    }
    /// Call it with every button of the screen.
    pub fn tally_press(&mut self, button: &str) -> bool {
        let again = button == "Start again";
        if again {
            self.keep.forget(self.id);
        }
        again
    }
    fn tally_lines(&mut self, out: &mut Vec<Row>, whole: bool, most: usize, wide: bool) {
        let tally = self.keep.tally_of(self.id, whole);
        if tally.empty() {
            if wide {
                nothing(out, "Nothing was counted yet.");
            }
            return;
        }
        let mut sum = tally.coins;
        let value = |id: &str, n: i64| self.prices.worth(id).unwrap_or(0.) * n as f64;
        let mut all: Vec<_> = tally
            .items
            .iter()
            .map(|(id, n)| (value(id, *n), id, *n))
            .collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.2.cmp(&a.2)));
        sum += all.iter().map(|a| a.0).sum::<f64>();
        let hours = tally.seconds / 3600.;
        if wide {
            head(out, &["What", "How many", "Worth"]);
        }
        for (worth, id, n) in all.iter().take(most) {
            let name = self.facts.name(id);
            if wide {
                cells(
                    out,
                    None,
                    vec![name, text::long(*n as f64), text::short(*worth)],
                );
            } else {
                row(
                    out,
                    &name,
                    format!("{} ({})", text::short(*n as f64), text::short(*worth)),
                );
            }
        }
        if wide {
            for (what, n) in &tally.times {
                cells(
                    out,
                    None,
                    vec![what.clone(), text::long(*n as f64), String::new()],
                );
            }
        }
        if tally.coins != 0. && wide {
            cells(
                out,
                None,
                vec!["Coins".into(), String::new(), text::short(tally.coins)],
            );
        }
        let tint = (sum < 0.).then_some(live::BAD);
        tinted(out, tint, "Profit", text::short(sum));
        if hours > 0.02 {
            tinted(out, tint, "In an hour", text::short(sum / hours));
        }
        row(out, "Time", text::span(tally.seconds));
    }
}
