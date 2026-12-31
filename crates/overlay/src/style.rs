//! How the HUD looks. A plugin only says what it shows, and a theme gives all of
//! them their letters, colors and shape. Players can make their own themes, and
//! one plugin can have a look for itself.
use kestrel_interface::Value;
use kestrel_plugins::{Setting, panel};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{collections::BTreeMap, rc::Rc, sync::LazyLock};

type Values = BTreeMap<String, Json>;
/// Ids are hud.FIELD for the theme in use and hud@PLUGIN.FIELD for one plugin.
const START: &str = "hud";
const MOST: usize = 32;
const NAME: usize = 24;
const FONT: &str = "Installed";

/// Everything a theme decides, as it is in Sparrow's own.
const FIELDS: &str = r##"[
    {"id": "text", "label": "Text", "kind": "color", "default": "#f2e6cf"},
    {"id": "back", "label": "Background", "kind": "color", "default": "#0f141b"},
    {"id": "alpha", "label": "Strength of the background", "kind": "slider", "default": 70.0, "min": 0, "max": 100, "step": 1, "unit": "%"},
    {"id": "letters", "under": "Letters", "label": "Letters", "kind": "choice", "default": "Pixel", "choices": ["Pixel", "Smooth", "Minecraft", "Installed"]},
    {"id": "grow", "label": "Letter size", "kind": "slider", "default": 100.0, "min": 50, "max": 200, "step": 1, "unit": "%"},
    {"id": "weight", "label": "Thickness", "kind": "slider", "default": 650.0, "min": 100, "max": 900, "step": 50},
    {"id": "corners", "under": "Shape", "label": "Corners", "kind": "choice", "default": "Small", "choices": ["Square", "Small", "Stepped", "Round"]},
    {"id": "radius", "label": "Roundness", "kind": "slider", "default": 6.0, "min": 1, "max": 24, "step": 1, "unit": " px"},
    {"id": "words", "under": "More colors", "label": "Names like Ping", "kind": "color", "default": "#f2e6cf"},
    {"id": "pressed", "label": "Pressed keys", "kind": "color", "default": "#f2e6cf"},
    {"id": "pressed_text", "label": "Letters on pressed keys", "kind": "color", "default": "#0f141b"},
    {"id": "line", "under": "Border and shadow", "label": "Border", "kind": "toggle", "default": false},
    {"id": "line_color", "label": "Border color", "kind": "color", "default": "#f2e6cf"},
    {"id": "thick", "label": "Border width", "kind": "slider", "default": 1.0, "min": 1, "max": 5, "step": 1, "unit": " px"},
    {"id": "shadow", "label": "Text shadow", "kind": "toggle", "default": false},
    {"id": "shade", "label": "Shadow color", "kind": "color", "default": "#000000"},
    {"id": "side", "under": "Spacing", "label": "Space at the sides", "kind": "slider", "default": 8.0, "min": 0, "max": 24, "step": 1, "unit": " px"},
    {"id": "tall", "label": "Height", "kind": "slider", "default": 26.0, "min": 14, "max": 48, "step": 1, "unit": " px"},
    {"id": "even", "label": "Same width for all", "kind": "toggle", "default": true},
    {"id": "word", "label": "Names like Ping", "kind": "choice", "default": "After", "choices": ["Before", "After"]},
    {"id": "classic", "under": "Hotbar and hearts", "label": "Like Minecraft's", "note": "Also the player list and the chat. Uses the pictures of your resource pack.", "kind": "toggle", "default": false}
]"##;
const SCALE: &str = r#"{"id": "scale", "label": "Scale of the HUD", "kind": "slider", "default": 1.0, "min": 0.5, "max": 3, "step": 0.05, "unit": "x"}"#;
/// Sparrow's themes with what is different from the list above.
const BASES: [(&str, &str, &str); 3] = [
    ("Sparrow", "Made for this client", "{}"),
    (
        "Classic",
        "Like most clients",
        r##"{"letters": "Smooth", "corners": "Square", "back": "#000000", "alpha": 45.0, "text": "#ffffff", "words": "#ffffff",
            "pressed": "#ffffff", "pressed_text": "#0f141b", "line_color": "#ffffff", "classic": true}"##,
    ),
    (
        "Minecraft",
        "Like the game itself",
        r##"{"letters": "Minecraft", "corners": "Square", "back": "#000000", "alpha": 45.0, "text": "#ffffff", "words": "#ffffff",
            "pressed": "#ffffff", "pressed_text": "#0f141b", "line_color": "#ffffff", "shadow": true, "side": 5.0, "tall": 22.0, "classic": true}"##,
    ),
];
/// A background and the text on it.
const PALETTES: [(&str, &str, &str); 8] = [
    ("Night", "#0f141b", "#f2e6cf"),
    ("Black", "#000000", "#ffffff"),
    ("Paper", "#f2e6cf", "#0f141b"),
    ("Lantern", "#1c1408", "#ffc46b"),
    ("Rust", "#8f4422", "#f2e6cf"),
    ("Sky", "#12304f", "#9fd0ff"),
    ("Forest", "#14301f", "#b4e08c"),
    ("Berry", "#3a1230", "#ffb3d9"),
];

static ALL: LazyLock<Vec<Setting>> =
    LazyLock::new(|| serde_json::from_str(FIELDS).expect("the list above"));
static SIZE: LazyLock<Setting> =
    LazyLock::new(|| serde_json::from_str(SCALE).expect("the line above"));
static OWN: LazyLock<Vec<(&str, Values)>> = LazyLock::new(|| {
    let usual = || ALL.iter().map(|s| (s.id.clone(), s.default.clone()));
    let one = |b: &(&'static str, &str, &str)| {
        let other: Values = serde_json::from_str(b.2).expect("the list above");
        (b.0, usual().chain(other).collect())
    };
    BASES.iter().map(one).collect()
});

/// A theme that a player made, or the look of one plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The theme it is, or started as.
    from: String,
    /// It isn't only another theme, but has changes of its own.
    own: bool,
    set: Values,
}
/// What the player chose about the HUD.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hud {
    /// Empty follows the menus.
    theme: String,
    scale: f64,
    mine: BTreeMap<String, Look>,
    plugins: BTreeMap<String, Look>,
}
impl Default for Hud {
    fn default() -> Self {
        Self {
            theme: String::new(),
            scale: 1.,
            mine: BTreeMap::new(),
            plugins: BTreeMap::new(),
        }
    }
}

fn base(name: &str) -> &'static Values {
    let found = OWN.iter().find(|b| b.0 == name);
    &found.unwrap_or(&OWN[0]).1
}
fn field(id: &str) -> Option<&'static Setting> {
    ALL.iter().find(|s| s.id == id)
}

impl Hud {
    /// Drop what doesn't fit, such as from a file someone edited.
    pub fn settle(&mut self) {
        // Sparrow's name until 2026-12-30, in what players saved and share.
        let looks = self.mine.values_mut().chain(self.plugins.values_mut());
        for name in looks.map(|l| &mut l.from).chain([&mut self.theme]) {
            if name == "Kestrel" {
                *name = OWN[0].0.into();
            }
        }
        self.scale = SIZE
            .fit(&self.scale.into())
            .and_then(|v| v.as_f64())
            .unwrap_or(1.);
        for look in self.mine.values_mut().chain(self.plugins.values_mut()) {
            look.set.retain(|id, v| match field(id) {
                Some(s) => s.fit(v).map(|fit| *v = fit).is_some(),
                None => id == "font" && v.as_str().is_some_and(|f| f.len() <= 100),
            });
        }
        self.mine
            .retain(|n, l| !n.trim().is_empty() && OWN.iter().any(|b| b.0 == l.from));
        if !self.has(&self.theme) {
            self.theme.clear();
        }
        let names: Vec<String> = self.names().collect();
        self.plugins.retain(|_, l| names.contains(&l.from));
    }
    fn names(&self) -> impl Iterator<Item = String> {
        let own = OWN.iter().map(|b| b.0.to_string());
        own.chain(self.mine.keys().cloned())
    }
    fn has(&self, name: &str) -> bool {
        self.names().any(|n| n == name)
    }
    /// The theme in use. `familiar` says that the menus are like Minecraft's.
    fn name(&self, familiar: bool) -> &str {
        match &*self.theme {
            "" if familiar => "Minecraft",
            "" => "Sparrow",
            name => name,
        }
    }
    fn values(&self, name: &str) -> Values {
        match self.mine.get(name) {
            Some(l) => Self::full(l),
            None => base(name).clone(),
        }
    }
    fn full(look: &Look) -> Values {
        let mut all = base(&look.from).clone();
        all.extend(look.set.clone());
        all
    }
    /// The look of a plugin, which is the theme's unless it has its own.
    fn of(&self, plugin: &str, familiar: bool) -> Values {
        match self.plugins.get(plugin) {
            Some(l) if l.own => Self::full(l),
            Some(l) => self.values(&l.from),
            None => self.values(self.name(familiar)),
        }
    }
    pub fn classic(&self, familiar: bool) -> bool {
        self.values(self.name(familiar))["classic"] == true
    }
    /// Old looks of plugins become their own. What a player decided since stays.
    pub fn adopt(&mut self, old: BTreeMap<String, Values>, familiar: bool) {
        for (plugin, set) in old {
            if !self.plugins.contains_key(&plugin) {
                let mut look = self.copy(self.name(familiar));
                look.set.extend(set);
                self.plugins.insert(plugin, look);
            }
        }
        self.settle();
    }

    /// The looks for the theme that draws the HUD: the common one under "", and
    /// those of plugins that differ.
    pub fn looks(&self, familiar: bool) -> BTreeMap<String, Value> {
        let all = self.plugins.keys().map(String::as_str).chain([""]);
        let one = |p: &str| (p.to_string(), shown(&self.of(p, familiar), self.scale));
        all.map(one).collect()
    }
    fn copy(&self, name: &str) -> Look {
        match self.mine.get(name) {
            Some(l) => Look {
                own: true,
                ..l.clone()
            },
            None => Look {
                from: name.into(),
                own: true,
                set: Values::new(),
            },
        }
    }
    fn free(&self) -> String {
        let all = (1..).map(|n| match n {
            1 => "My theme".to_string(),
            n => format!("My theme {n}"),
        });
        all.into_iter().find(|n| !self.has(n)).unwrap_or_default()
    }

    /// The setting that an id stands for, with its value now.
    fn find(&self, id: &str) -> Option<(&'static Setting, Json)> {
        let (place, name) = id.strip_prefix(START)?.split_once('.')?;
        if place.is_empty() && name == "scale" {
            return Some((&SIZE, self.scale.into()));
        }
        let look = match place.strip_prefix('@') {
            Some(plugin) => self.plugins.get(plugin).filter(|l| l.own)?,
            None => self.mine.get(&self.theme)?,
        };
        let s = field(name)?;
        let now = look.set.get(name).unwrap_or(&base(&look.from)[name]);
        Some((s, now.clone()))
    }
    fn set(&mut self, id: &str, value: Option<Json>) {
        let Some((place, name)) = id.strip_prefix(START).and_then(|r| r.split_once('.')) else {
            return;
        };
        if place.is_empty() && name == "scale" {
            self.scale = value.and_then(|v| v.as_f64()).unwrap_or(1.);
            return;
        }
        let look = match place.strip_prefix('@') {
            Some(plugin) => self.plugins.get_mut(plugin),
            None => self.mine.get_mut(&self.theme),
        };
        if let Some(look) = look {
            match value {
                Some(value) => look.set.insert(name.into(), value),
                None => look.set.remove(name),
            };
        }
    }
    /// The look that `place` names: a plugin, or the theme in use for "".
    fn place(&mut self, place: &str) -> Option<&mut Look> {
        match place {
            "" => self.mine.get_mut(&self.theme),
            plugin => self.plugins.get_mut(plugin).filter(|l| l.own),
        }
    }
    /// Carry out a theme's action. False for those that aren't about the HUD's look.
    pub fn act(&mut self, action: &str, args: &[Value], familiar: bool) -> bool {
        let word = |i: usize| args.get(i).map_or(String::new(), |a| a.text().to_string());
        let (first, second) = (word(0), word(1));
        match action {
            "option_press" | "option_choose" | "option_slide" | "option_type" => {
                let Some((s, now)) = self.find(&first) else {
                    return first.starts_with("hud.") || first.starts_with("hud@");
                };
                if let Some(new) = s.fit(&panel::changed(s, &now, action, args)) {
                    self.set(&first, Some(new));
                }
            }
            "option_reset" if self.find(&first).is_some() => self.set(&first, None),
            "hud_theme" if self.has(&first) => self.theme = first,
            "hud_make" if self.mine.len() < MOST => {
                let name = self.free();
                let look = self.copy(self.name(familiar));
                self.mine.insert(name.clone(), look);
                self.theme = name;
            }
            "hud_rename" => {
                let name: String = first.trim().chars().take(NAME).collect();
                let taken = self.names().any(|n| n.eq_ignore_ascii_case(&name));
                let same = name.eq_ignore_ascii_case(&self.theme);
                if name.is_empty()
                    || (taken && !same)
                    || name.chars().any(char::is_control)
                    || !self.mine.contains_key(&self.theme)
                {
                    return true;
                }
                let old = std::mem::replace(&mut self.theme, name.clone());
                if let Some(look) = self.mine.remove(&old) {
                    self.mine.insert(name.clone(), look);
                }
                for look in self.plugins.values_mut().filter(|l| l.from == old) {
                    look.from.clone_from(&name);
                }
            }
            "hud_delete" => {
                // Plugins that used it keep how they look.
                let old = std::mem::take(&mut self.theme);
                if let Some(look) = self.mine.remove(&old) {
                    let used = self.plugins.values_mut().filter(|l| l.from == old);
                    used.for_each(|l| *l = look.clone());
                } else {
                    self.theme = old;
                }
            }
            "hud_colors" => {
                let Some(p) = PALETTES.iter().find(|p| p.0 == second) else {
                    return true;
                };
                if let Some(look) = self.place(&first) {
                    look.set.insert("back".into(), p.1.into());
                    look.set.insert("pressed_text".into(), p.1.into());
                    for id in ["text", "words", "pressed", "line_color"] {
                        look.set.insert(id.into(), p.2.into());
                    }
                }
            }
            // Something new to start from. The time picks, since it only has to differ.
            "hud_mix" => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let mut seed = now.map_or(0, |t| t.subsec_nanos() as usize / 100);
                let mut any = |of: usize| {
                    let at = seed % of;
                    seed /= of;
                    at
                };
                let colors = PALETTES[any(PALETTES.len())].0;
                let letters = ["Pixel", "Smooth", "Minecraft"][any(3)];
                let corners = ["Square", "Small", "Stepped", "Round"][any(4)];
                let alpha = [45., 70., 100.][any(3)];
                self.act(
                    "hud_colors",
                    &[first.as_str().into(), colors.into()],
                    familiar,
                );
                if let Some(look) = self.place(&first) {
                    look.set.insert("letters".into(), letters.into());
                    look.set.insert("corners".into(), corners.into());
                    look.set.insert("alpha".into(), alpha.into());
                }
            }
            "hud_font" if second.len() <= 100 => {
                if let Some(look) = self.place(&first) {
                    look.set.insert("font".into(), second.into());
                    look.set.insert("letters".into(), FONT.into());
                }
            }
            // One plugin: "" is the HUD's theme, "own" its own look, and else a theme's name.
            "hud_plugin" => match &*second {
                "" => {
                    self.plugins.remove(&first);
                }
                "own" => {
                    let from = self.plugins.get(&first).map(|l| (l.own, l.from.clone()));
                    let look = match from {
                        Some((true, _)) => return true,
                        Some((false, name)) => self.copy(&name),
                        None => self.copy(self.name(familiar)),
                    };
                    self.plugins.insert(first, look);
                }
                name if self.has(name) => {
                    let look = Look {
                        from: name.into(),
                        ..Look::default()
                    };
                    self.plugins.insert(first, look);
                }
                _ => {}
            },
            // One plugin looks like another.
            "hud_copy" => {
                match self.plugins.get(&first).cloned() {
                    Some(look) => self.plugins.insert(second, look),
                    None => self.plugins.remove(&second),
                };
            }
            "hud_same" => self.plugins.clear(),
            "hud_share" if self.mine.len() < MOST => {
                if let Some(look) = self.place(&first).cloned() {
                    let name = self.free();
                    self.mine.insert(name.clone(), look);
                    self.plugins.remove(&first);
                    self.theme = name;
                }
            }
            "hud_theme" | "hud_make" | "hud_font" | "hud_share" => {}
            _ => return false,
        }
        true
    }

    /// What the menus show about it.
    pub fn data(&self, familiar: bool) -> Value {
        let now = self.name(familiar);
        let themes = self.names().map(|n| {
            let about = BASES.iter().find(|b| b.0 == n).map_or("Yours", |b| b.1);
            Value::map([
                ("id", n.as_str().into()),
                ("name", n.as_str().into()),
                ("note", about.into()),
                ("on", (n == now).into()),
                ("mine", self.mine.contains_key(&n).into()),
                ("look", shown(&self.values(&n), 1.)),
            ])
        });
        let own = self.plugins.iter().map(|(plugin, look)| {
            let place = format!("{START}@{plugin}");
            let data = Value::map([
                ("theme", look.from.as_str().into()),
                ("own", look.own.into()),
                ("maker", maker(look, &place)),
            ]);
            (plugin.clone(), data)
        });
        let mine = self.mine.get(now);
        Value::map([
            ("theme", now.into()),
            ("mine", mine.is_some().into()),
            (
                "scale",
                panel::control("hud.scale", &SIZE, &self.scale.into()),
            ),
            ("themes", themes.collect()),
            ("maker", mine.map_or(Value::Null, |l| maker(l, START))),
            ("plugins", Value::Map(Rc::new(own.collect()))),
            ("others", (self.plugins.len() as f64).into()),
        ])
    }
}

fn parts(color: &Value) -> [f64; 3] {
    let [r, g, b, _] = color.color().unwrap_or([1.; 4]);
    [r, g, b].map(f64::from)
}
/// How light a color looks, from 0 to 1.
fn light(c: [f64; 3]) -> f64 {
    let one = |x: f64| match x {
        x if x <= 0.03928 => x / 12.92,
        x => ((x + 0.055) / 1.055).powf(2.4),
    };
    let [r, g, b] = c.map(one);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// A color that can't be read on `back` moves toward white or black until it can.
pub(crate) fn readable(color: &Value, back: &Value) -> Value {
    let (mut now, behind) = (parts(color), light(parts(back)));
    let to = if behind > 0.3 { 0. } else { 1. };
    let far = |c: f64| (c.max(behind) + 0.05) / (c.min(behind) + 0.05);
    for _ in 0..20 {
        if far(light(now)) >= 7. {
            break;
        }
        now = now.map(|x| x + (to - x) * 0.12);
    }
    let [r, g, b] = now.map(|x| x as f32);
    Value::Color([r, g, b, 1.])
}
/// What is good, a warning and bad: like Minecraft's colors, or Sparrow's own for a
/// dark or a light background, made easier to read where that is needed.
fn grades(classic: bool, back: &Value) -> [Value; 3] {
    let all = if light(parts(back)) > 0.3 {
        ["#2f6b24", "#8a5200", "#a92f20"]
    } else if classic {
        ["#7dff8a", "#ffd84d", "#ff6b6b"]
    } else {
        ["#a9cf86", "#ffc46b", "#f08a7a"]
    };
    all.map(|c| readable(&panel::shade(&c.into()), back))
}

/// The controls for a look that can be changed, and what it looks like.
fn maker(look: &Look, place: &str) -> Value {
    if !look.own {
        return Value::Null;
    }
    let all = Hud::full(look);
    let from = base(&look.from);
    let is = |id: &str, value: &str| all[id] == value;
    let smooth = is("letters", "Smooth") || is("letters", FONT);
    let shown_now = |id: &str| match id {
        "grow" | "weight" => smooth,
        "radius" => is("corners", "Round"),
        "line_color" | "thick" => all["line"] == true,
        "shade" => all["shadow"] == true && !is("letters", "Minecraft"),
        _ => true,
    };
    let controls = ALL.iter().filter(|s| shown_now(&s.id)).map(|s| {
        // Resetting goes back to the theme it started as.
        let s = Setting {
            default: from[&s.id].clone(),
            ..s.clone()
        };
        let control = panel::control(&format!("{place}.{}", s.id), &s, &all[&s.id]);
        (s.id.clone(), control)
    });
    let colors = PALETTES.iter().map(|p| {
        Value::map([
            ("name", p.0.into()),
            ("back", panel::shade(&p.1.into())),
            ("text", panel::shade(&p.2.into())),
            ("on", (is("back", p.1) && is("text", p.2)).into()),
        ])
    });
    let font = all.get("font").and_then(Json::as_str).unwrap_or_default();
    Value::map([
        ("controls", Value::Map(Rc::new(controls.collect()))),
        ("colors", colors.collect()),
        ("font", font.into()),
        ("fonts", is("letters", FONT).into()),
        ("look", shown(&all, 1.)),
    ])
}

/// A look the way the theme draws it. Sizes are in pixels of a window 540 high.
fn shown(all: &Values, scale: f64) -> Value {
    let word = |id: &str| all.get(id).and_then(Json::as_str).unwrap_or_default();
    let num = |id: &str| all[id].as_f64().unwrap_or(0.);
    let on = |id: &str| all[id] == true;
    let letters = word("letters");
    let smooth = letters == "Smooth" || letters == FONT;
    let grow = if smooth { num("grow") / 100. } else { 1. };
    // Names and numbers, and the words beside them: font, size and weight.
    let face = if letters == FONT {
        word("font")
    } else {
        "Manrope"
    };
    let (font, size, small) = match letters {
        "Pixel" => ("Jersey 10", 18.667, 10.5),
        "Minecraft" => ("Minecraft", 8., 8.),
        _ => (face, 14.5 * grow, 14.5 * grow),
    };
    let (weight, light) = match letters {
        "Pixel" => (400., 700.),
        "Minecraft" => (400., 400.),
        _ => (num("weight"), num("weight")),
    };
    let strong = |v: Value, alpha: f64| match v {
        Value::Color([r, g, b, _]) => Value::Color([r, g, b, alpha as f32]),
        v => v,
    };
    let (step, corner) = match word("corners") {
        "Square" => (0., 0.),
        "Small" => (1., 1.),
        "Stepped" => (1., 2.),
        _ => (0., num("radius")),
    };
    let color = |id: &str| panel::shade(&all[id]);
    let [good, warn, bad] = grades(on("classic"), &color("back"));
    Value::map([
        ("scale", scale.into()),
        // Letters made of pixels only grow in whole ones.
        ("whole", (!smooth).into()),
        ("game", (letters == "Minecraft").into()),
        ("font", font.into()),
        ("size", size.into()),
        ("weight", weight.into()),
        (
            "word_font",
            if letters == "Pixel" { face } else { font }.into(),
        ),
        ("word_size", small.into()),
        ("word_weight", light.into()),
        ("text", color("text")),
        (
            "words",
            strong(color("words"), if letters == "Pixel" { 0.85 } else { 1. }),
        ),
        ("back", strong(color("back"), num("alpha") / 100.)),
        ("solid", color("back")),
        ("good", good),
        ("warn", warn),
        ("bad", bad),
        ("pressed", strong(color("pressed"), 0.92)),
        ("pressed_text", color("pressed_text")),
        ("step", step.into()),
        ("corner", corner.into()),
        ("line", if on("line") { num("thick") } else { 0. }.into()),
        ("line_color", color("line_color")),
        ("shadow", f64::from(u8::from(on("shadow"))).into()),
        ("shade", strong(color("shade"), 0.67)),
        ("side", num("side").into()),
        ("tall", num("tall").into()),
        ("wide", if on("even") { 82. } else { 0. }.into()),
        ("before", (word("word") == "Before").into()),
        ("classic", on("classic").into()),
        // For themes from before this, which got these for each plugin.
        ("alpha", num("alpha").into()),
        ("word", word("word").into()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: &Value, id: &str) -> String {
        v.field(id).text().to_string()
    }

    #[test]
    fn a_theme_can_be_made_changed_and_thrown_away() {
        let mut h = Hud::default();
        assert_eq!((h.name(false), h.name(true)), ("Sparrow", "Minecraft"));
        assert!(h.classic(true) && !h.classic(false));
        let mut go = |action: &str, args: &[Value]| {
            assert!(h.act(action, args, false), "{action}");
            h.clone()
        };
        // Sparrow's own never change.
        assert_eq!(
            go("option_choose", &["hud.text".into(), "#123456".into()]),
            Hud::default()
        );
        go("hud_theme", &["Classic".into()]);
        go("hud_make", &[]);
        go("hud_rename", &["kestrel".into()]);
        assert_eq!(go("hud_rename", &["  Sunset ".into()]).theme, "Sunset");
        go("option_type", &["hud.text".into(), "F80".into()]);
        go("option_type", &["hud.text".into(), "red".into()]);
        go("option_slide", &["hud.scale".into(), 0.2.into()]);
        go("hud_font", &["".into(), "Comic Sans MS".into()]);
        go("hud_plugin", &["fps".into(), "Sunset".into()]);
        go("hud_plugin", &["ping".into(), "own".into()]);
        let now = go("hud_colors", &["ping".into(), "Sky".into()]);
        let looks = now.looks(false);
        assert_eq!(text(&looks[""], "font"), "Comic Sans MS");
        assert_eq!(
            looks[""].field("text").color(),
            Some([1., 136. / 255., 0., 1.])
        );
        assert_eq!(looks["fps"], looks[""]);
        assert_ne!(looks["ping"], looks[""]);
        assert_eq!(looks[""].field("scale").num(), Some(1.));
        let same = go("hud_copy", &["ping".into(), "cps".into()]).looks(false);
        assert_eq!(same["cps"], same["ping"]);
        let back = go("hud_copy", &["reach".into(), "cps".into()]);
        assert!(!back.plugins.contains_key("cps"));
        let mut last = go("hud_delete", &[]);
        assert_eq!(last.name(false), "Sparrow");
        assert_eq!(text(&last.looks(false)["fps"], "font"), "Comic Sans MS");
        // The same again after a restart.
        let file = serde_json::to_string(&last).unwrap();
        let mut read: Hud = serde_json::from_str(&file).unwrap();
        read.settle();
        assert_eq!(read, last);
        let mut mixed = last.clone();
        assert!(mixed.act("hud_mix", &["ping".into()], false));
        assert!(mixed.plugins["ping"].set.contains_key("corners"));
        mixed.settle();
        assert!(mixed.plugins["ping"].set.contains_key("alpha"));
        assert!(last.act("hud_share", &["ping".into()], false));
        assert_eq!((last.theme.as_str(), last.plugins.len()), ("My theme", 1));
        assert!(!last.act("option_press", &["calm".into()], false));
    }

    #[test]
    fn a_plugins_color_can_be_read_on_every_background() {
        let color = |c: &str| panel::shade(&c.into());
        for (_, back, text) in PALETTES {
            let back = color(back);
            let far = |c: &Value| {
                let (a, b) = (light(parts(c)), light(parts(&back)));
                (a.max(b) + 0.05) / (a.min(b) + 0.05)
            };
            for c in ["#1f5a2a", "#ffff00", "#7f7f7f", text] {
                // Rust is neither dark nor light, so white is as far as it goes.
                assert!(far(&readable(&color(c), &back)) > 5.8, "{c}");
            }
            for c in grades(false, &back) {
                assert!(far(&c) > 5.8, "{back:?} {c:?}");
            }
        }
        // What reads well already stays as the plugin wants it.
        let yellow = color("#ffff00");
        assert_eq!(readable(&yellow, &color("#0f141b")), yellow);
    }

    #[test]
    fn damaged_and_old_looks_are_put_right() {
        let file = r##"{"theme": "Gone", "scale": 90, "mine": {
            "A": {"from": "Kestrel", "own": true, "set": {"alpha": 400, "text": "blue", "what": 1}}, "B": {"from": "Nothing"}},
            "plugins": {"fps": {"from": "B"}, "cps": {"from": "A"}}}"##;
        let mut h: Hud = serde_json::from_str(file).unwrap();
        h.settle();
        assert_eq!((h.theme.as_str(), h.scale), ("", 3.));
        assert_eq!(
            h.mine["A"].set,
            Values::from([("alpha".into(), 100.0.into())])
        );
        assert_eq!(h.mine.len() + h.plugins.len(), 2);
        let old = |text: &str| Values::from([("text".into(), text.into())]);
        h.adopt(
            [
                ("fps".into(), old("#ff0000")),
                ("cps".into(), old("#ff0000")),
            ]
            .into(),
            true,
        );
        assert_eq!(h.plugins["fps"].from, "Minecraft");
        assert!(!h.plugins["cps"].own);
    }
}
