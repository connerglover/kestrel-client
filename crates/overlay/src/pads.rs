//! What the menus and the HUD show about a controller: its buttons, what they do, the
//! radial menu and the keyboard on the screen.
use crate::Options;
use kestrel_interface::Value;

/// Every button's setting, in the order that the bridge reads them.
pub const BUTTONS: [&str; 22] = [
    "pad_a",
    "pad_b",
    "pad_x",
    "pad_y",
    "pad_up",
    "pad_down",
    "pad_left",
    "pad_right",
    "pad_start",
    "pad_back",
    "pad_lb",
    "pad_rb",
    "pad_lt",
    "pad_rt",
    "pad_ls",
    "pad_rs",
    "pad_p1",
    "pad_p2",
    "pad_p3",
    "pad_p4",
    "pad_touch",
    "pad_more",
];
/// The parts of the radial menu, from the top on around.
pub const WHEEL: [&str; 8] = [
    "pad_w0", "pad_w1", "pad_w2", "pad_w3", "pad_w4", "pad_w5", "pad_w6", "pad_w7",
];
/// What a button can do beside the game's and the plugins' keys, in the order that Pad.java has.
pub const ACTIONS: [&str; 16] = [
    "Jump",
    "Sneak",
    "Attack",
    "Use",
    "Inventory",
    "Drop item",
    "Next item",
    "Previous item",
    "Sprint",
    "Player list",
    "Chat",
    "Change view",
    "Pick block",
    "Quick menu",
    "Pause",
    "Radial menu",
];
/// The game's keys for the same things.
const TWICE: [&str; 15] = [
    "key.jump",
    "key.sneak",
    "key.attack",
    "key.use",
    "key.inventory",
    "key.drop",
    "key.sprint",
    "key.playerlist",
    "key.chat",
    "key.togglePerspective",
    "key.pickItem",
    "key.forward",
    "key.back",
    "key.left",
    "key.right",
];
/// On both sides of the drawing.
const LEFT: [usize; 8] = [12, 10, 14, 4, 6, 7, 5, 9];
const RIGHT: [usize; 8] = [13, 11, 3, 2, 1, 0, 15, 8];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

/// The connected controller that was touched last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    /// The same for every controller of its make.
    pub make: String,
    pub name: String,
    pub kind: Kind,
    /// How full it is, if it has a battery.
    pub battery: Option<u8>,
    pub motion: bool,
    /// The buttons that it has, one bit for each.
    pub has: u32,
    pub down: u32,
    pub sticks: [[f32; 2]; 2],
    /// The dead zones in percent, once they were measured.
    pub loose: Option<[u8; 2]>,
    /// All that are connected, with a number for each.
    pub all: Vec<(u32, String)>,
}

fn kind(options: &Options, device: Option<&Device>) -> Kind {
    match options.text("pad_names") {
        "Xbox" => Kind::Xbox,
        "PlayStation" => Kind::PlayStation,
        "Nintendo" => Kind::Nintendo,
        _ => device.map_or(Kind::Xbox, |d| d.kind),
    }
}

/// How a button looks: its name or a picture, its shape and its color.
pub fn glyph(kind: Kind, button: usize) -> Value {
    const CROSS: &str = "M2.5 2.5L9.5 9.5M9.5 2.5L2.5 9.5";
    const RING: &str = "M6 1.8A4.2 4.2 0 1 0 6 10.2A4.2 4.2 0 1 0 6 1.8z";
    let (name, path, line, tint) = match (button, kind) {
        (0, Kind::PlayStation) => ("", CROSS, true, "blue"),
        (1, Kind::PlayStation) => ("", RING, true, "red"),
        (2, Kind::PlayStation) => ("", "M2.2 2.2H9.8V9.8H2.2z", true, "pink"),
        (3, Kind::PlayStation) => ("", "M6 1.8L10.6 9.8H1.4z", true, "green"),
        (0, Kind::Xbox) => ("A", "", false, "green"),
        (1, Kind::Xbox) => ("B", "", false, "red"),
        (2, Kind::Xbox) => ("X", "", false, "blue"),
        (3, Kind::Xbox) => ("Y", "", false, "yellow"),
        (0, Kind::Nintendo) => ("B", "", false, ""),
        (1, Kind::Nintendo) => ("A", "", false, ""),
        (2, Kind::Nintendo) => ("Y", "", false, ""),
        (3, Kind::Nintendo) => ("X", "", false, ""),
        (4, _) => ("", "M6 2L10 8H2z", false, ""),
        (5, _) => ("", "M6 10L2 4H10z", false, ""),
        (6, _) => ("", "M2 6L8 2V10z", false, ""),
        (7, _) => ("", "M10 6L4 10V2z", false, ""),
        (16, _) => ("P1", "", false, ""),
        (17, _) => ("P2", "", false, ""),
        (18, _) => ("P3", "", false, ""),
        (19, _) => ("P4", "", false, ""),
        (20, _) => ("Pad", "", false, ""),
        _ => {
            let names = match button {
                8 => ["Menu", "Options", "Plus"],
                9 => ["View", "Create", "Minus"],
                10 => ["LB", "L1", "L"],
                11 => ["RB", "R1", "R"],
                12 => ["LT", "L2", "ZL"],
                13 => ["RT", "R2", "ZR"],
                14 => ["L", "L3", "L"],
                15 => ["R", "R3", "R"],
                _ => ["Share", "Mute", "Capture"],
            };
            (names[kind as usize], "", false, "")
        }
    };
    let shape = match button {
        12 | 13 => "trigger",
        4..=11 | 16.. => "bar",
        _ => "round",
    };
    let said = match button {
        0..4 if name.is_empty() => ["Cross", "Circle", "Square", "Triangle"][button],
        4..8 => ["Up", "Down", "Left", "Right"][button - 4],
        _ => name,
    };
    Value::map([
        ("name", name.into()),
        ("said", said.into()),
        ("path", path.into()),
        ("line", line.into()),
        ("tint", tint.into()),
        ("shape", shape.into()),
    ])
}

/// How an action is called. `keys` are the game's and the plugins' own.
fn label(what: &str, keys: &Value) -> String {
    if !what.contains('.') {
        return what.into();
    }
    let key = keys.list().iter().find(|k| &*k.field("id").text() == what);
    key.map_or("Nothing".into(), |k| k.field("label").text().to_string())
}

/// Everything about the controller, for the settings and for hints in menus.
pub fn page(device: Option<&Device>, options: &Options, keys: &Value) -> Value {
    let of = kind(options, device);
    let one = |id: &str, name: Value| {
        let what = options.bound(id);
        Value::map([
            ("id", id.into()),
            ("does", label(what, keys).as_str().into()),
            ("what", what.into()),
            ("glyph", name),
        ])
    };
    let held = device.map_or(0, |d| d.down);
    let has = device.map_or(0, |d| d.has);
    let button = |i: &usize| one(BUTTONS[*i], glyph(of, *i));
    let part = |id: &&str| one(id, Value::Null);
    let extra: Vec<_> = (16..BUTTONS.len()).filter(|i| has & 1 << i != 0).collect();
    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    let mut choice = |what: &str, label: &str, group: &str| {
        let one = Value::map([("what", what.into()), ("label", label.into())]);
        match groups.iter_mut().find(|g| g.0 == group) {
            Some(g) => g.1.push(one),
            None => groups.push((group.into(), vec![one])),
        }
    };
    for a in ["Nothing"].iter().chain(&ACTIONS) {
        choice(a, a, "");
    }
    // A plugin only hears a key that it has.
    let more = keys.list().iter().filter(|k| {
        let id = k.field("id").text();
        let deaf = id.starts_with("plugin.") && k.field("code").num() == Some(0.);
        id.contains('.') && !TWICE.contains(&&*id) && !deaf
    });
    let text = |k: &Value, name: &str| k.field(name).text();
    more.for_each(|k| choice(&text(k, "id"), &text(k, "label"), &text(k, "group")));
    let choices = groups.into_iter().map(|(name, all)| {
        Value::map([
            ("name", name.as_str().into()),
            ("all", all.into_iter().collect()),
        ])
    });
    let stick = |i: usize| -> Value {
        let at = device.map_or([0.; 2], |d| d.sticks[i]);
        at.iter().map(|n| Value::from(f64::from(*n))).collect()
    };
    let loose = device.and_then(|d| d.loose);
    let loose = loose.map(|[l, r]| format!("Left {l}%, right {r}%"));
    let all = device.map(|d| &*d.all).unwrap_or_default().iter();
    let all = all.map(|(id, name)| {
        Value::map([
            ("id", f64::from(*id).into()),
            ("name", name.as_str().into()),
        ])
    });
    let down = BUTTONS.iter().enumerate();
    Value::map([
        ("on", options.on("pad").into()),
        ("here", device.is_some().into()),
        ("name", device.map_or("", |d| &*d.name).into()),
        (
            "battery",
            f64::from(device.and_then(|d| d.battery).map_or(-1, i32::from)).into(),
        ),
        ("motion", device.is_some_and(|d| d.motion).into()),
        ("own", options.pad_own().into()),
        ("loose", loose.unwrap_or_default().as_str().into()),
        ("all", all.collect()),
        ("left", LEFT.iter().map(button).collect()),
        ("right", RIGHT.iter().map(button).collect()),
        ("extra", extra.iter().map(button).collect()),
        ("wheel", WHEEL.iter().map(part).collect()),
        ("choices", choices.collect()),
        (
            "down",
            Value::map(down.map(|(i, id)| (*id, (held & 1 << i != 0).into()))),
        ),
        ("sticks", [stick(0), stick(1)].into_iter().collect()),
    ])
}

/// What the buttons do right now. Each hint is a button's number plus 100, or that of an
/// action, whose button is looked up. `sides` puts them left and right, as on the controller.
pub fn hints(
    all: &[(i32, String)],
    options: &Options,
    device: Option<&Device>,
    sides: bool,
) -> Value {
    let of = kind(options, device);
    let find = |what: i32| {
        if let Ok(button) = usize::try_from(what - 100) {
            return Some(button).filter(|b| *b < BUTTONS.len());
        }
        let name = ACTIONS.get(usize::try_from(what).ok()?)?;
        BUTTONS.iter().position(|b| options.bound(b) == *name)
    };
    let all: Vec<_> = { all.iter() }
        .filter_map(|(what, text)| Some((find(*what)?, text)))
        .collect();
    let list = |left: Option<bool>| -> Value {
        let on = all
            .iter()
            // The two at the bottom keep both sides equally long.
            .filter(|(b, _)| left.is_none_or(|l| l == (*b < 2 || LEFT.contains(b))));
        on.map(|(b, text)| Value::map([("glyph", glyph(of, *b)), ("text", text.as_str().into())]))
            .collect()
    };
    if sides {
        Value::map([("left", list(Some(true))), ("right", list(Some(false)))])
    } else {
        list(None)
    }
}

/// The radial menu while it is open. `at` is the part that the stick points to.
pub fn wheel(at: Option<usize>, options: &Options, keys: &Value) -> Value {
    let parts = WHEEL.iter().enumerate().map(|(i, id)| {
        Value::map([
            ("name", label(options.bound(id), keys).as_str().into()),
            ("on", (at == Some(i)).into()),
        ])
    });
    parts.collect()
}

/// The keyboard on the screen: which key is chosen and whether letters are capital.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typer {
    pub row: usize,
    pub at: usize,
    pub shift: bool,
}
/// What pressing a key of it does.
#[derive(Debug, PartialEq)]
pub enum Typed {
    Text(String),
    Delete,
    Send,
    Nothing,
}
const LAST: [&str; 5] = ["Shift", "/", "Space", "Delete", "Send"];
impl Typer {
    fn rows(language: &str) -> [&'static str; 4] {
        match language.get(..2).unwrap_or_default() {
            "de" => ["1234567890ß", "qwertzuiopü", "asdfghjklöä", "yxcvbnm,.-?"],
            "fr" => ["1234567890é", "azertyuiopè", "qsdfghjklmà", "wxcvbn,.-'?"],
            "es" => ["1234567890¿", "qwertyuiop'", "asdfghjklñ-", "zxcvbnm,.¡?"],
            "pt" => ["1234567890ã", "qwertyuiop'", "asdfghjklç-", "zxcvbnm,.é?"],
            _ => ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.?"],
        }
    }
    fn key(self, c: char) -> char {
        if !self.shift {
            return c;
        }
        match c {
            '1' => '!',
            '2' => '@',
            '3' => '#',
            '4' => '$',
            '5' => '%',
            '6' => '&',
            '7' => '*',
            '8' => '(',
            '9' => ')',
            '0' => '=',
            ',' => ';',
            '.' => ':',
            '-' => '_',
            '\'' => '"',
            '?' => '+',
            'ß' => 'ß',
            c => c.to_uppercase().next().unwrap_or(c),
        }
    }
    /// Go on by one key, around the ends.
    pub fn go(&mut self, right: i32, down: i32, language: &str) {
        let rows = Self::rows(language);
        let wide = |row: usize| rows.get(row).map_or(LAST.len(), |r| r.chars().count());
        let round = |n: usize, by: i32, of: usize| (n as i32 + by).rem_euclid(of as i32) as usize;
        if down != 0 {
            let from = wide(self.row);
            self.row = round(self.row, down, 5);
            // The keys below are wider, so stay at the same place and not at the same number.
            let to = wide(self.row);
            self.at = ((self.at * 2 + 1) * to / (from * 2)).min(to - 1);
        }
        self.at = round(self.at, right, wide(self.row));
    }
    pub fn press(&mut self, language: &str) -> Typed {
        let typed = match Self::rows(language).get(self.row) {
            Some(row) => {
                let c = row.chars().nth(self.at).unwrap_or(' ');
                Typed::Text(self.key(c).to_string())
            }
            None => match self.at {
                0 => {
                    self.shift = !self.shift;
                    return Typed::Nothing;
                }
                1 => Typed::Text(if self.shift { "\\" } else { "/" }.into()),
                2 => Typed::Text(" ".into()),
                3 => Typed::Delete,
                _ => Typed::Send,
            },
        };
        // Only the next letter, as at the start of a sentence.
        self.shift = false;
        typed
    }
    pub fn data(self, language: &str, options: &Options, device: Option<&Device>) -> Value {
        let of = kind(options, device);
        let key = |row: usize, at: usize, name: &str, glyph: Value, wide: f64| {
            Value::map([
                ("name", name.into()),
                ("on", ((row, at) == (self.row, self.at)).into()),
                ("glyph", glyph),
                ("wide", wide.into()),
            ])
        };
        let rows = Self::rows(language).into_iter().enumerate();
        let letters = rows.map(|(r, row)| -> Value {
            let keys = row.chars().enumerate();
            keys.map(|(i, c)| key(r, i, &self.key(c).to_string(), Value::Null, 1.))
                .collect()
        });
        let below = [(14, 1.6), (99, 1.), (3, 3.4), (2, 1.7), (8, 1.7)];
        let last = LAST.iter().zip(below).enumerate();
        let last = last.map(|(i, (name, (button, wide)))| {
            let glyph = match button {
                99 => Value::Null,
                b => glyph(of, b),
            };
            key(4, i, name, glyph, wide)
        });
        let last: Value = last.collect();
        letters.chain([last]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> (tempfile::TempDir, Options) {
        let dir = tempfile::tempdir().unwrap();
        let options = Options::open(&dir.path().join("o.json"), 70.).unwrap().0;
        (dir, options)
    }
    fn keys() -> Value {
        let key = |id: &str, label: &str, code: f64| {
            Value::map([
                ("id", id.into()),
                ("label", label.into()),
                ("group", "Any".into()),
                ("code", code.into()),
            ])
        };
        [
            key("key.jump", "Jump", 57.),
            key("key.screenshot", "Take Screenshot", 60.),
            key("plugin.zoom.key", "Zoom", 46.),
            key("plugin.freelook.key", "Freelook", 0.),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn a_button_can_be_any_key_of_the_game_and_of_plugins() {
        let (_dir, mut options) = options();
        let what = |all: &Value| -> Vec<String> {
            let groups = all.field("choices");
            let all = groups.list().iter().map(|g| g.field("all"));
            all.flat_map(|a| a.list().to_vec())
                .map(|c| c.field("what").text().to_string())
                .collect()
        };
        let all = page(None, &options, &keys());
        assert!(what(&all).contains(&"key.screenshot".into()));
        assert!(what(&all).contains(&"plugin.zoom.key".into()));
        // Jump is there already, and nobody hears a key that a plugin doesn't have.
        assert!(
            !what(&all)
                .iter()
                .any(|w| w == "key.jump" || w == "plugin.freelook.key")
        );
        options.bind("pad_a", "plugin.zoom.key");
        let all = page(None, &options, &keys());
        let a = all.field("right").list()[5].clone();
        assert_eq!(
            (&*a.field("id").text(), &*a.field("does").text()),
            ("pad_a", "Zoom")
        );
        options.bind("pad_a", "Jump");
        assert_eq!(options.bound("pad_a"), "Jump");
        options.bind("pad_a", "nonsense");
        assert_eq!(options.bound("pad_a"), "Jump");
    }

    #[test]
    fn a_controller_can_have_settings_of_its_own() {
        let (dir, mut options) = options();
        options.pad_is("make1");
        options.set_num("pad_look", 150.);
        options.set_pad_own(true);
        options.set_num("pad_look", 60.);
        options.bind("pad_a", "key.screenshot");
        assert_eq!(
            (options.num("pad_look"), options.bound("pad_a")),
            (60., "key.screenshot")
        );
        options.pad_is("make2");
        assert_eq!(
            (options.num("pad_look"), options.bound("pad_a")),
            (150., "Jump")
        );
        options.save().unwrap();
        let mut again = Options::open(&dir.path().join("o.json"), 70.).unwrap().0;
        again.pad_is("make1");
        assert_eq!(
            (again.num("pad_look"), again.bound("pad_a")),
            (60., "key.screenshot")
        );
        again.reset_one("pad_look");
        assert_eq!(again.num("pad_look"), 100.);
        again.set_pad_own(false);
        assert_eq!(again.num("pad_look"), 150.);
    }

    #[test]
    fn hints_find_the_button_of_an_action() {
        let (_dir, mut options) = options();
        let ask = [
            (2, "Break".to_string()),
            (15, "Radial".into()),
            (100, "Take".into()),
            (900, "No".into()),
        ];
        options.bind("pad_down", "Nothing");
        let all = hints(&ask, &options, None, true);
        let names = |side: &str| -> Vec<String> {
            let all = all.field(side);
            let name = |h: &Value| h.field("glyph").field("name").text().to_string();
            all.list().iter().map(name).collect()
        };
        assert_eq!(
            (names("left"), names("right")),
            (vec!["A".into()], vec!["RT".into()])
        );
    }

    #[test]
    fn words_are_typed_with_the_cross() {
        let mut t = Typer::default();
        t.go(-1, 0, "en");
        assert_eq!(t.press("en"), Typed::Text("0".into()));
        t.go(1, 1, "en");
        assert_eq!(t.press("en"), Typed::Text("q".into()));
        t.go(0, -2, "en");
        assert_eq!((t.row, t.at), (4, 0));
        assert_eq!(t.press("en"), Typed::Nothing);
        t.go(0, 2, "en");
        assert_eq!(t.press("en"), Typed::Text("W".into()));
        assert_eq!(t.press("en"), Typed::Text("w".into()));
        t.go(0, -2, "en");
        t.go(-1, 0, "en");
        assert_eq!(t.press("en"), Typed::Send);
        // Every language's rows are as long as each other, so that they line up.
        for language in ["en", "de", "fr", "es", "pt"] {
            let rows = Typer::rows(language).map(|r| r.chars().count());
            assert!(rows.iter().all(|n| *n == rows[0]), "{language} {rows:?}");
        }
    }
}
