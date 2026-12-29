//! The list of plugins with their settings, as themes see it. The launcher and
//! the game's menu share it, so both show and change the same things.
use crate::{
    About, Choices, Kind, Result, Setting,
    about::{self, GRID, color},
    sketch::{self, Stroke},
};
use kestrel_interface::Value;
use serde_json::Value as Json;
use std::{collections::BTreeMap, rc::Rc};

/// Settings are named plugin.ID.SETTING, next to a menu's other settings.
const START: &str = "plugin.";
/// The choice that stands for a drawing, in another setting of its plugin.
const DRAWN: &str = "Drawn";

/// Names for keys, with the numbers the game uses. Mouse buttons are below 0.
const KEYS: &[(i32, &str)] = &[
    (0, "Not set"),
    (-100, "Left button"),
    (-99, "Right button"),
    (-98, "Middle button"),
    (1, "Escape"),
    (12, "-"),
    (13, "="),
    (14, "Backspace"),
    (15, "Tab"),
    (26, "["),
    (27, "]"),
    (28, "Enter"),
    (29, "Left Ctrl"),
    (39, ";"),
    (40, "'"),
    (41, "`"),
    (42, "Left Shift"),
    (43, "\\"),
    (51, ","),
    (52, "."),
    (53, "/"),
    (54, "Right Shift"),
    (55, "Numpad *"),
    (56, "Left Alt"),
    (57, "Space"),
    (58, "Caps Lock"),
    (69, "Num Lock"),
    (70, "Scroll Lock"),
    (74, "Numpad -"),
    (78, "Numpad +"),
    (83, "Numpad ."),
    (87, "F11"),
    (88, "F12"),
    (156, "Numpad Enter"),
    (157, "Right Ctrl"),
    (181, "Numpad /"),
    (184, "Right Alt"),
    (199, "Home"),
    (200, "Up"),
    (201, "Page Up"),
    (203, "Left"),
    (205, "Right"),
    (207, "End"),
    (208, "Down"),
    (209, "Page Down"),
    (210, "Insert"),
    (211, "Delete"),
];
pub fn key_name(code: i32) -> String {
    if let Some(key) = KEYS.iter().find(|k| k.0 == code) {
        return key.1.into();
    }
    // Rows of keys whose numbers follow one another.
    for (first, row) in [
        (2, "1234567890"),
        (16, "QWERTYUIOP"),
        (30, "ASDFGHJKL"),
        (44, "ZXCVBNM"),
    ] {
        let at = usize::try_from(code - first).ok();
        if let Some(letter) = at.and_then(|i| row.chars().nth(i)) {
            return letter.into();
        }
    }
    match code {
        59..=68 => format!("F{}", code - 58),
        71..=73 => format!("Numpad {}", code - 64),
        75..=77 => format!("Numpad {}", code - 71),
        79..=81 => format!("Numpad {}", code - 78),
        82 => "Numpad 0".into(),
        -97..=-1 => format!("Button {}", code + 101),
        _ => format!("Key {code}"),
    }
}

fn digits(n: f64) -> String {
    format!("{}", (n * 100.).round() / 100.)
}
fn text(setting: &Setting, value: &Json) -> String {
    match setting.kind {
        Kind::Slider => format!("{}{}", digits(value.as_f64().unwrap_or(0.)), setting.unit),
        Kind::Key => key_name(value.as_i64().unwrap_or(0) as i32),
        _ => value.as_str().unwrap_or_default().into(),
    }
}

/// The value of each setting by its name, for the theme that draws the plugin.
/// Without a plugin these are what a look starts as.
pub fn options(about: Option<(&About, &Choices)>) -> Value {
    let look = about::look();
    let mut all: BTreeMap<String, Value> = BTreeMap::new();
    let own = about
        .iter()
        .flat_map(|(a, c)| a.settings.iter().map(|s| (s, c.seen(a, &s.id))));
    for (s, value) in look.iter().map(|s| (s, s.default.clone())).chain(own) {
        let value = match s.kind {
            Kind::Toggle => (value == true).into(),
            Kind::Slider | Kind::Key => value.as_f64().unwrap_or(0.).into(),
            Kind::Choice | Kind::Drawing | Kind::Text => value.as_str().unwrap_or_default().into(),
            // Colors that follow the theme come in as what they are now.
            Kind::Color => shade(&value),
        };
        all.insert(s.id.clone(), value);
    }
    Value::Map(Rc::new(all.into_iter().collect()))
}

/// A setting as themes draw it, under the id that its actions get.
pub fn control(id: &str, s: &Setting, value: &Json) -> Value {
    painted(id, s, value, value, false)
}
/// The same for a color that shows as another one. `idle` says that it does nothing now.
fn painted(id: &str, s: &Setting, value: &Json, seen: &Json, idle: bool) -> Value {
    let n = value.as_f64().unwrap_or(0.);
    let span = (s.max - s.min).max(1e-9);
    let kind = match s.kind {
        Kind::Toggle => "toggle",
        Kind::Slider => "slider",
        Kind::Choice => "choice",
        Kind::Color => "color",
        Kind::Key => "key",
        Kind::Drawing => "drawing",
        Kind::Text => "text",
    };
    // How thick the pen is for a drawing of lines. One of points is filled instead.
    let pen = |code: &str| Value::from(f64::from(u8::from(code.starts_with('v'))));
    let picture = |code: &str| match s.kind {
        Kind::Drawing => Value::from(shape(code).as_str()),
        _ => "".into(),
    };
    Value::map([
        ("id", id.into()),
        ("under", s.under.as_str().into()),
        ("label", s.label.as_str().into()),
        ("note", s.note.as_str().into()),
        ("warn", "".into()),
        ("idle", idle.into()),
        ("changed", (*value != s.default).into()),
        ("find", "".into()),
        ("kind", kind.into()),
        ("on", (*value == true).into()),
        ("text", text(s, value).as_str().into()),
        // The number of a key.
        ("code", if s.kind == Kind::Key { n } else { 0. }.into()),
        ("at", ((n - s.min) / span).into()),
        ("step", (s.step / span).into()),
        ("color", shade(seen)),
        (
            "choices",
            s.choices.iter().map(|c| Value::from(c.as_str())).collect(),
        ),
        ("picture", picture(value.as_str().unwrap_or_default())),
        ("pictures", s.choices.iter().map(|c| picture(c)).collect()),
        ("pen", pen(value.as_str().unwrap_or_default())),
        ("pens", s.choices.iter().map(|c| pen(c)).collect()),
    ])
}
/// A drawing as the path of an icon.
fn shape(code: &str) -> String {
    if let Some(all) = sketch::read(code) {
        return sketch::path(&all);
    }
    let places = about::drawn(code).unwrap_or_default();
    let on = places.iter().enumerate().filter(|p| *p.1);
    on.map(|(i, _)| format!("M{} {}h1v1h-1z", i % GRID, i / GRID))
        .collect()
}
/// A color that is written as #rrggbb.
pub fn shade(value: &Json) -> Value {
    let n = value.as_str().and_then(color).unwrap_or(0);
    let part = |by: u32| (n >> by & 255) as f32 / 255.;
    Value::Color([part(16), part(8), part(0), 1.])
}

/// Whether a setting can do something with the others as they are.
fn used(about: &About, choices: &Choices, s: &Setting) -> bool {
    let Some((id, some)) = s.needs.split_first() else {
        return true;
    };
    let value = choices.value(about, id);
    let right = value == true || some.iter().any(|c| value == c.as_str());
    right && about.setting(id).is_some_and(|o| used(about, choices, o))
}

/// One plugin. `added` says that the player added it, and `first` that it
/// starts a group, which is the one with the number `part`.
fn plugin(
    about: &About,
    choices: &Choices,
    added: bool,
    stop: Option<Stop>,
    first: bool,
    part: usize,
) -> Value {
    let mut any = false;
    let settings: Vec<_> = about
        .settings
        .iter()
        .filter(|s| !s.hidden)
        .map(|s| {
            let value = choices.value(about, &s.id);
            any |= value != s.default;
            let seen = choices.seen(about, &s.id);
            let id = format!("{START}{}.{}", about.id, s.id);
            painted(&id, s, &value, &seen, !used(about, choices, s))
        })
        .collect();
    let sees = about::sees(&about.reads, &about.changes);
    let mut find = format!("{} {} {}", about.name, about.note, about.words);
    for s in about.settings.iter().filter(|s| !s.hidden) {
        find = format!("{find} {}", s.label);
    }
    let screen = about.screen.as_ref().map(|s| {
        let key = about.opener().map(|o| choices.value(about, &o.id));
        let key = key.and_then(|k| k.as_i64()).filter(|k| *k != 0);
        let key = key.map_or(String::new(), |k| key_name(k as i32));
        Value::map([
            ("icon", s.icon.as_str().into()),
            ("width", f64::from(s.width).into()),
            ("height", f64::from(s.height).into()),
            ("key", key.as_str().into()),
        ])
    });
    Value::map([
        ("author", about.author.as_str().into()),
        ("version", about.version.as_str().into()),
        ("opens", (choices.on(about) && screen.is_some()).into()),
        ("screen", screen.unwrap_or_default()),
        ("id", about.id.as_str().into()),
        ("name", about.name.as_str().into()),
        ("note", about.note.as_str().into()),
        ("words", about.words.as_str().into()),
        ("group", about.group.as_str().into()),
        ("hud", about.hud().into()),
        ("on", choices.on(about).into()),
        (
            "stopped",
            stop.as_ref().map_or("", |s| s.text.as_str()).into(),
        ),
        ("stopped_all", stop.is_some_and(|s| s.all).into()),
        ("changed", any.into()),
        ("added", added.into()),
        ("first", first.into()),
        ("part", (part as f64).into()),
        ("find", find.as_str().into()),
        ("sees", sees.as_str().into()),
        ("settings", settings.into_iter().collect()),
    ])
}

/// What the server's rules keep a plugin from: everything it does, or a part of that.
pub struct Stop {
    pub all: bool,
    pub text: String,
}

/// Every plugin, in the order given. `added` are the ones the player added, and
/// `stopped` those that the server's rules keep off.
pub fn data<'a>(
    all: impl Iterator<Item = &'a About>,
    choices: &Choices,
    added: &dyn Fn(&str) -> bool,
    stopped: &dyn Fn(&About) -> Option<Stop>,
) -> Value {
    let (mut group, mut part) = ("", 0);
    all.map(|a| {
        let first = std::mem::replace(&mut group, &a.group) != a.group;
        part += usize::from(first);
        plugin(a, choices, added(&a.id), stopped(a), first, part)
    })
    .collect()
}

/// The plugin and setting that a setting's name in the theme stands for.
pub fn named<'a>(all: &[&'a About], id: &str) -> Option<(&'a About, &'a Setting)> {
    let (plugin, setting) = id.strip_prefix(START)?.split_once('.')?;
    let about = all.iter().find(|a| a.id == plugin)?;
    Some((about, about.setting(setting)?))
}

/// Whoever changes a plugin wants to see what that does.
fn wake(about: &About, choices: &mut Choices) -> Result<()> {
    if about.wakes() && !choices.on(about) {
        choices.switch(&about.id, true)?;
    }
    Ok(())
}

/// Carry out a theme's action. Nothing for actions that aren't about plugins.
pub fn act(
    all: &[&About],
    choices: &mut Choices,
    action: &str,
    args: &[Value],
) -> Option<Result<()>> {
    let word = |i: usize| {
        args.get(i)
            .map(|a| a.text().to_string())
            .unwrap_or_default()
    };
    let first = word(0);
    match action {
        "plugin_set" => {
            let known = all.iter().any(|a| a.id == first);
            return Some(if known {
                choices.switch(&first, args.get(1).is_some_and(Value::truthy))
            } else {
                Err("That plugin is not installed.".into())
            });
        }
        "plugin_reset" => return Some(choices.reset(&first)),
        _ if !first.starts_with(START) => return None,
        _ => {}
    }
    let known = matches!(
        action,
        "option_press"
            | "option_choose"
            | "option_slide"
            | "option_type"
            | "option_reset"
            | "option_draw"
            | "option_circle"
    );
    if !known {
        return None;
    }
    let Some((about, s)) = named(all, &first) else {
        return Some(Ok(()));
    };
    let now = choices.value(about, &s.id);
    // Whoever draws wants to see it, whatever shape was chosen before.
    let user = about
        .settings
        .iter()
        .find(|u| u.choices.iter().any(|c| c == DRAWN));
    if action != "option_reset"
        && let Err(e) = wake(about, choices)
    {
        return Some(Err(e));
    }
    if s.kind == Kind::Drawing
        && action != "option_reset"
        && let Some(user) = user
        && let Err(e) = choices.set(about, &user.id, &DRAWN.into())
    {
        return Some(Err(e));
    }
    if s.kind == Kind::Drawing && action != "option_reset" {
        if args.get(1).is_some_and(|w| &*w.text() == "undo") {
            // Whatever changed nothing is skipped.
            let last = choices.drawings.iter();
            let Some(at) = last.clone().rposition(|d| d.0 == first && d.1 != now) else {
                return Some(Ok(()));
            };
            let old = choices.drawings[at].1.clone();
            choices.drawings.truncate(at);
            return Some(choices.set(about, &s.id, &old));
        }
        // A whole stroke is one change.
        let drags = matches!(action, "option_draw" | "option_circle");
        if !drags || args.get(4).is_some_and(Value::truthy) {
            if choices.drawings.len() == 100 {
                choices.drawings.remove(0);
            }
            choices.drawings.push((first.clone(), now.clone()));
        }
    }
    let lines = now.as_str().and_then(sketch::read);
    if matches!(action, "option_draw" | "option_circle")
        && let Some(before) = lines
    {
        let along = |i: usize| {
            let at = args.get(i).and_then(Value::num).unwrap_or(0.);
            (at.clamp(0., 1.) * 2. * GRID as f64).round() as u8
        };
        let to = (along(1), along(2));
        let yes = |i: usize| args.get(i).is_some_and(Value::truthy);
        if yes(4) {
            choices.stroke = Some(Stroke { before, from: to });
        }
        let Some(stroke) = &choices.stroke else {
            return Some(Ok(()));
        };
        let all = stroke.to(to, action == "option_circle", yes(3));
        return Some(choices.set(about, &s.id, &sketch::write(&all).into()));
    }
    if action == "option_draw" {
        // The first place of a stroke decides whether it draws or wipes.
        let Some((mut places, at, mirror, first)) = stroke(&now, args) else {
            return Some(Ok(()));
        };
        if first {
            choices.brush = !places[at];
        }
        let (x, y) = (at % GRID, at / GRID);
        let across = GRID - 1;
        let all = [
            (x, y),
            (across - x, y),
            (x, across - y),
            (across - x, across - y),
        ];
        for (x, y) in &all[..if mirror { 4 } else { 1 }] {
            places[y * GRID + x] = choices.brush;
        }
        return Some(choices.set(about, &s.id, &about::code(&places).into()));
    }
    Some(choices.set(about, &s.id, &changed(s, &now, action, args)))
}
/// A drawing, the place that is touched, whether all four quarters change and
/// whether the stroke begins.
fn stroke(now: &Json, args: &[Value]) -> Option<(Vec<bool>, usize, bool, bool)> {
    let places = about::drawn(now.as_str()?)?;
    let along = |i: usize| {
        let at = args.get(i).and_then(Value::num).unwrap_or(0.);
        ((at * GRID as f64) as usize).min(GRID - 1)
    };
    let yes = |i: usize| args.get(i).is_some_and(Value::truthy);
    Some((places, along(2) * GRID + along(1), yes(3), yes(4)))
}
/// What one of the `option_` actions makes of a setting. It may not fit yet.
pub fn changed(s: &Setting, now: &Json, action: &str, args: &[Value]) -> Json {
    let word = |i: usize| {
        args.get(i)
            .map(|a| a.text().to_string())
            .unwrap_or_default()
    };
    match action {
        "option_press" => (*now != true).into(),
        "option_choose" if s.kind == Kind::Drawing => {
            let lines = now.as_str().and_then(sketch::read);
            let places = now.as_str().and_then(about::drawn).unwrap_or_default();
            match (&*word(1), lines) {
                ("clear", Some(_)) => sketch::write(&[]).into(),
                ("turn", Some(all)) => sketch::write(&sketch::turn(&all)).into(),
                ("smooth", None) => match sketch::smooth(&places) {
                    Some(all) => sketch::write(&all).into(),
                    None => now.clone(),
                },
                ("clear", _) => about::code(&[false; GRID * GRID]).into(),
                ("turn", _) => {
                    let from = |i: usize| (GRID - 1 - i % GRID) * GRID + i / GRID;
                    let turned = (0..places.len()).map(|i| places[from(i)]);
                    about::code(&turned.collect::<Vec<_>>()).into()
                }
                (other, _) => other.into(),
            }
        }
        "option_type" if s.kind == Kind::Drawing => word(1).trim().to_lowercase().into(),
        "option_type" if s.kind == Kind::Text => word(1).trim().into(),
        "option_choose" => word(1).to_lowercase_if(s.kind == Kind::Color).into(),
        "option_slide" => {
            let at = args.get(1).and_then(Value::num).unwrap_or(0.);
            (s.min + (s.max - s.min) * at.clamp(0., 1.)).into()
        }
        "option_type" if s.kind == Kind::Color => {
            let typed = word(1).trim().to_lowercase();
            let mut typed = typed.trim_start_matches('#').to_string();
            // Short codes such as #abc.
            if typed.chars().count() == 3 {
                typed = typed.chars().flat_map(|c| [c, c]).collect();
            }
            format!("#{typed}").into()
        }
        "option_type" => {
            let typed = word(1).replace(',', ".");
            let digits = |c: &char| c.is_ascii_digit() || matches!(c, '-' | '.');
            let start = typed.trim().chars().take_while(digits).collect::<String>();
            start.parse::<f64>().map_or(Json::Null, Json::from)
        }
        _ => s.default.clone(),
    }
}

trait Lower {
    fn to_lowercase_if(self, yes: bool) -> String;
}
impl Lower for String {
    fn to_lowercase_if(self, yes: bool) -> String {
        if yes { self.to_lowercase() } else { self }
    }
}

/// Use a key for a setting. 0 leaves it without one.
pub fn key(all: &[&About], choices: &mut Choices, id: &str, code: i32) -> Result<()> {
    match named(all, id) {
        Some((about, s)) if s.kind == Kind::Key => {
            if code != 0 {
                wake(about, choices)?;
            }
            choices.set(about, &s.id, &code.into())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_drawn_turned_and_shared() {
        let empty = "0".repeat(57);
        let text = format!(
            r#"{{"id":"look","name":"Look","note":"A test","group":"HUD","settings":[
            {{"id":"own","label":"Own","kind":"drawing","default":"{empty}","choices":["{empty}"]}},
            {{"id":"shape","label":"Shape","kind":"choice","default":"Dot","choices":["Dot","Drawn"]}}]}}"#
        );
        let about: About = serde_json::from_str(&text).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        let mut go = |action: &str, args: &[Value]| {
            let mut all = vec!["plugin.look.own".into()];
            all.extend_from_slice(args);
            act(&[&about], &mut choices, action, &all).unwrap().unwrap();
            let code = choices.value(&about, "own");
            code.as_str().unwrap().to_string()
        };
        let draw = |x: f64, y: f64, all: bool, first: bool| {
            [
                ((x + 0.5) / 15.).into(),
                ((y + 0.5) / 15.).into(),
                all.into(),
                first.into(),
            ]
        };
        let rows = |code: String| -> Vec<u16> {
            let row = |r: &[bool]| r.iter().fold(0, |n, on| n * 2 + u16::from(*on));
            let places = about::drawn(&code).unwrap();
            places.chunks(GRID).map(row).collect()
        };
        // A stroke along the top, in all quarters.
        go("option_draw", &draw(0., 0., true, true));
        let all = rows(go("option_draw", &draw(1., 0., true, false)));
        let both = 0b110_0000_0000_0011;
        assert_eq!((all[0], all[14], all[7]), (both, both, 0));
        // One that begins on a point wipes.
        let wiped = go("option_draw", &draw(0., 0., false, true));
        assert_eq!(rows(wiped)[0], 0b010_0000_0000_0011);
        let turned = go("option_choose", &["turn".into()]);
        let some = rows(turned.clone());
        assert_eq!((some[0], some[1], some[14]), (16384, 16385, 16385));
        go("option_type", &["not a drawing".into()]);
        assert_eq!(turned, go("option_type", &["12".into()]));
        // Its points become lines, and each step can be taken back.
        let lines = go("option_choose", &["smooth".into()]);
        assert!(lines.starts_with('v'));
        assert_eq!(go("option_choose", &["undo".into()]), turned);
        assert_eq!(go("option_choose", &["clear".into()]), empty);
        go("option_choose", &["smooth".into()]);
        go("option_draw", &draw(7., 2., false, true));
        assert_eq!(go("option_draw", &draw(7., 5., false, false)), "vlf5fb");
        assert_eq!(
            go("option_circle", &draw(7., 7., false, true)),
            "vlf5fboff1"
        );
        assert_eq!(
            go("option_circle", &draw(7., 12., false, false)),
            "vlf5fboffa"
        );
        assert_eq!(go("option_choose", &["undo".into()]), "vlf5fb");
        assert_eq!(go("option_choose", &["turn".into()]), "vljfpf");
        assert_eq!(go("option_choose", &["clear".into()]), "v");
        assert_eq!(choices.value(&about, "shape"), DRAWN);
        assert!(choices.on(&about));
        // Turning it off lasts until something is changed again.
        choices.switch("look", false).unwrap();
        let reset = ["plugin.look.own".into()];
        act(&[&about], &mut choices, "option_reset", &reset);
        assert!(!choices.on(&about));
    }
    fn choices_follow(about: &About) {
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        let args = ["plugin.look.shade".into(), "theme".into()];
        act(&[about], &mut choices, "option_choose", &args);
        assert!(choices.follow("#102030".into()) && !choices.follow("#102030".into()));
        assert_eq!(choices.value(about, "shade"), "theme");
        assert_eq!(choices.numbers(about)[1], 0x102030 as f32);
        let shown = plugin(about, &choices, false, None, true, 1);
        let settings = shown.field("settings");
        let shade = &settings.list()[1];
        assert_eq!(&*shade.field("text").text(), "theme");
        assert!(shade.field("changed").truthy());
        assert_eq!(shade.field("color"), super::shade(&"#102030".into()));
    }
    #[test]
    fn a_change_shows_and_a_setting_without_use_hides() {
        let read = |changes: &str| {
            let text = format!(
                r#"{{"id":"look","name":"Look","note":"A test","group":"View","changes":["{changes}"],"settings":[
                {{"id":"fill","label":"Fill","kind":"choice","default":"None","choices":["None","All"]}},
                {{"id":"how","label":"How","kind":"toggle","default":true,"needs":["fill","All"]}},
                {{"id":"key","label":"Key","kind":"key","default":0,"needs":["how"]}}]}}"#
            );
            serde_json::from_str::<About>(&text).unwrap()
        };
        let about = read("outline_fill");
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        let idle = |choices: &Choices| -> Vec<bool> {
            let shown = plugin(&about, choices, false, None, true, 1);
            let all = shown.field("settings");
            all.list()
                .iter()
                .map(|s| s.field("idle").truthy())
                .collect()
        };
        assert_eq!(idle(&choices), [false, true, true]);
        let args = ["plugin.look.fill".into(), "All".into()];
        act(&[&about], &mut choices, "option_choose", &args);
        assert!(choices.on(&about));
        assert_eq!(idle(&choices), [false; 3]);
        act(
            &[&about],
            &mut choices,
            "option_press",
            &["plugin.look.how".into()],
        );
        assert_eq!(idle(&choices), [false, false, true]);
        // A key alone wakes it too, but not where servers or others are concerned.
        choices.switch("look", false).unwrap();
        key(&[&about], &mut choices, "plugin.look.key", 0).unwrap();
        assert!(!choices.on(&about));
        key(&[&about], &mut choices, "plugin.look.key", 30).unwrap();
        assert!(choices.on(&about));
        assert!(!read("look_around").wakes() && !read("speaks").wakes());
        assert!(!read("free_camera").wakes());
    }
    #[test]
    fn settings_change_through_a_themes_actions() {
        let about: About = serde_json::from_str(
            r##"{"id":"look","name":"Look","note":"A test","group":"Tests","reads":["keys","fight"],"settings":[
            {"id":"far","label":"Far","kind":"slider","default":2.0,"min":1,"max":5,"step":0.5,"unit":"x"},
            {"id":"shade","label":"Shade","kind":"color","default":"#ffffff"},
            {"id":"key","label":"Key","kind":"key","default":46},
            {"id":"way","label":"Way","kind":"choice","default":"Up","choices":["Up","Down"]}]}"##,
        )
        .unwrap();
        let folder = tempfile::tempdir().unwrap();
        let (mut choices, _) = Choices::open(&folder.path().join("plugins.json"), 1);
        let all = [&about];
        let mut go = |action: &str, args: &[Value]| {
            let done = act(&all, &mut choices, action, args);
            done.map(|d| d.unwrap()).is_some()
        };
        assert!(go("option_slide", &["plugin.look.far".into(), 0.26.into()]));
        assert!(go(
            "option_type",
            &["plugin.look.shade".into(), "FF8000".into()]
        ));
        assert!(go(
            "option_type",
            &["plugin.look.shade".into(), "red".into()]
        ));
        choices_follow(&about);
        assert!(go(
            "option_choose",
            &["plugin.look.way".into(), "Down".into()]
        ));
        assert!(go(
            "option_choose",
            &["plugin.look.way".into(), "Left".into()]
        ));
        assert!(!go("option_press", &["fullscreen".into()]));
        assert!(!go("play", &[]));
        assert!(
            act(
                &all,
                &mut choices,
                "plugin_set",
                &["gone".into(), true.into()]
            )
            .unwrap()
            .is_err()
        );
        key(&all, &mut choices, "plugin.look.key", -96).unwrap();
        let shown = data(all.into_iter(), &choices, &|_| false, &|_| {
            Some(Stop {
                all: true,
                text: "Off here".into(),
            })
        });
        let look = &shown.list()[0];
        assert_eq!(&*look.field("stopped").text(), "Off here");
        assert!(look.field("stopped_all").truthy());
        let texts: Vec<_> = look
            .field("settings")
            .list()
            .iter()
            .map(|s| s.field("text").text().to_string())
            .collect();
        assert_eq!(texts, ["2x", "#ff8000", "Button 5", "Down"]);
        assert_eq!(
            &*look.field("sees").text(),
            "It can see when you move, jump and click and your own hits."
        );
        act(
            &all,
            &mut choices,
            "option_type",
            &["plugin.look.far".into(), "4,4x".into()],
        );
        assert_eq!(choices.numbers(&about)[0], 4.5);
        assert_eq!(
            [30, 25, 59, 79, 200, 11].map(key_name),
            ["A", "P", "F1", "Numpad 1", "Up", "0"]
        );
    }
}
