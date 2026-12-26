//! Values that themes compute with and hosts expose.
use std::{collections::BTreeMap, rc::Rc};

pub type Rgba = [f32; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Percent(f64),
    Text(Rc<str>),
    Color(Rgba),
    List(Rc<Vec<Value>>),
    Map(Rc<BTreeMap<String, Value>>),
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(n) | Self::Percent(n) => *n != 0.,
            Self::Text(s) => !s.is_empty(),
            Self::List(l) => !l.is_empty(),
            Self::Color(_) | Self::Map(_) => true,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn color(&self) -> Option<Rgba> {
        match self {
            Self::Color(c) => Some(*c),
            _ => None,
        }
    }
    pub fn text(&self) -> Rc<str> {
        match self {
            Self::Text(s) => s.clone(),
            Self::Num(n) => n.to_string().into(),
            Self::Percent(n) => format!("{n}%").into(),
            Self::Bool(b) => b.to_string().into(),
            _ => "".into(),
        }
    }
    pub fn list(&self) -> &[Value] {
        match self {
            Self::List(l) => l,
            _ => &[],
        }
    }
    /// What is in a list.
    pub fn items(&self) -> &[Value] {
        match self {
            Self::List(l) => l,
            _ => &[],
        }
    }
    pub fn field(&self, name: &str) -> Value {
        match self {
            Self::Map(m) => m.get(name).cloned().unwrap_or_default(),
            _ => Self::Null,
        }
    }
    pub fn map(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Self {
        Self::Map(Rc::new(
            entries.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        ))
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::Text(s.into())
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}
impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Self::Num(n)
    }
}
impl FromIterator<Value> for Value {
    fn from_iter<T: IntoIterator<Item = Value>>(items: T) -> Self {
        Self::List(Rc::new(items.into_iter().collect()))
    }
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Built-in functions with their accepted argument counts.
pub const FUNCTIONS: &[(&str, usize, usize)] = &[
    ("mix", 3, 3),
    ("alpha", 2, 2),
    ("min", 2, 2),
    ("max", 2, 2),
    ("clamp", 3, 3),
    ("round", 1, 1),
    ("floor", 1, 1),
    ("ceil", 1, 1),
    ("range", 1, 1),
    ("abs", 1, 1),
    ("number", 1, 1),
    ("sin", 1, 1),
    ("mod", 2, 2),
    ("len", 1, 1),
    ("lower", 1, 1),
    ("upper", 1, 1),
    ("first", 1, 1),
    ("contains", 2, 2),
    ("filter", 3, 3),
    ("sort", 2, 2),
    ("toggle", 2, 2),
    ("pick", 2, 2),
    ("pack", 2, 2),
    ("tint", 3, 3),
    ("tones", 1, 1),
    ("code", 1, 1),
];

/// Give each of a list its place in a grid, by how many cells `wide` and `high`
/// it is. Later ones fill the gaps that larger ones left.
fn pack(list: &[Value], across: f64) -> Value {
    let across = across.clamp(1., 24.) as usize;
    let size = |v: &Value, name: &str| v.field(name).num().unwrap_or(1.).clamp(1., 24.) as usize;
    let mut rows = Vec::<Vec<bool>>::new();
    let mut placed = Vec::new();
    for item in list {
        let (wide, high) = (size(item, "wide").min(across), size(item, "high"));
        let free = |rows: &[Vec<bool>], x: usize, y: usize| {
            let mut under = rows.iter().skip(y).take(high);
            under.all(|r| !r[x..x + wide].contains(&true))
        };
        let mut spots = (0..).flat_map(|y| (0..=across - wide).map(move |x| (x, y)));
        // An empty row at the latest has room.
        let Some((x, y)) = spots.find(|(x, y)| free(&rows, *x, *y)) else {
            break;
        };
        rows.resize(rows.len().max(y + high), vec![false; across]);
        for row in &mut rows[y..y + high] {
            row[x..x + wide].fill(true);
        }
        placed.push((item, [x, y, wide, high]));
    }
    let all = rows.len() as f64;
    let one = |(item, at): (&Value, [usize; 4])| {
        let mut map = match item {
            Value::Map(m) => (**m).clone(),
            _ => BTreeMap::new(),
        };
        let names = ["x", "y", "wide", "high"];
        map.extend(
            names
                .into_iter()
                .zip(at)
                .map(|(k, n)| (k.into(), (n as f64).into())),
        );
        map.insert("lines".into(), all.into());
        Value::Map(Rc::new(map))
    };
    placed.into_iter().map(one).collect()
}

pub fn call(name: &str, args: &[Value]) -> Value {
    let n = |i: usize| args[i].num().unwrap_or(0.);
    match name {
        "mix" => match (&args[0], &args[1]) {
            (Value::Color(a), Value::Color(b)) => {
                Value::Color(mix(*a, *b, n(2).clamp(0., 1.) as f32))
            }
            (Value::Num(a), Value::Num(b)) => Value::Num(a + (b - a) * n(2)),
            _ => Value::Null,
        },
        // A color by where it is on the wheel, how strong and how bright, each from 0 to 1.
        "tint" => {
            let [at, strong, bright] = [0, 1, 2].map(|i| n(i).clamp(0., 1.) as f32);
            let part = |shift: f32| {
                let k = (shift + at * 6.) % 6.;
                bright - bright * strong * k.min(4. - k).clamp(0., 1.)
            };
            Value::Color([part(5.), part(3.), part(1.), 1.])
        }
        // The same three numbers of a color.
        "tones" => {
            let [r, g, b, _] = args[0].color().unwrap_or([0., 0., 0., 1.]);
            let (high, low) = (r.max(g).max(b), r.min(g).min(b));
            let span = high - low;
            let at = match high {
                _ if span == 0. => 0.,
                h if h == r => ((g - b) / span).rem_euclid(6.),
                h if h == g => (b - r) / span + 2.,
                _ => (r - g) / span + 4.,
            };
            let strong = if high == 0. { 0. } else { span / high };
            let all = [at / 6., strong, high];
            all.iter().map(|n| Value::from(f64::from(*n))).collect()
        }
        "code" => args[0].color().map_or(Value::Null, |[r, g, b, _]| {
            let [r, g, b] = [r, g, b].map(|n| (n * 255.).round() as u8);
            format!("#{r:02x}{g:02x}{b:02x}").as_str().into()
        }),
        "alpha" => args[0].color().map_or(Value::Null, |c| {
            Value::Color([c[0], c[1], c[2], n(1).clamp(0., 1.) as f32])
        }),
        "min" => n(0).min(n(1)).into(),
        "max" => n(0).max(n(1)).into(),
        "clamp" => n(0).min(n(2)).max(n(1)).into(),
        "round" => n(0).round().into(),
        "floor" => n(0).floor().into(),
        "ceil" => n(0).ceil().into(),
        // The numbers from 0 up to this one.
        "range" => (0..n(0).clamp(0., 200.) as u32)
            .map(|i| Value::from(f64::from(i)))
            .collect(),
        "abs" => n(0).abs().into(),
        "number" => {
            let typed = args[0].text().trim().parse().ok();
            typed.filter(|n: &f64| n.is_finite()).unwrap_or(0.).into()
        }
        "sin" => n(0).sin().into(),
        "mod" if n(1) != 0. => n(0).rem_euclid(n(1)).into(),
        "len" => match &args[0] {
            Value::Text(s) => (s.chars().count() as f64).into(),
            v => (v.list().len() as f64).into(),
        },
        "lower" => args[0].text().to_lowercase().as_str().into(),
        "upper" => args[0].text().to_uppercase().as_str().into(),
        "first" => args[0]
            .text()
            .chars()
            .take(1)
            .collect::<String>()
            .as_str()
            .into(),
        "contains" if matches!(args[0], Value::List(_)) => args[0].list().contains(&args[1]).into(),
        // Search helper. Case never matters.
        "contains" => args[0]
            .text()
            .to_lowercase()
            .contains(&args[1].text().to_lowercase())
            .into(),
        // Those of a list whose field has this text in it, or is this number or switch.
        "filter" if matches!(args[2], Value::Num(_) | Value::Bool(_)) => {
            let name = args[1].text();
            let same = |v: &&Value| v.field(&name) == args[2];
            args[0].list().iter().filter(same).cloned().collect()
        }
        "filter" => {
            let text = args[2].text().trim().to_lowercase();
            let name = args[1].text();
            let has = |v: &&Value| v.field(&name).text().to_lowercase().contains(&text);
            args[0].list().iter().filter(has).cloned().collect()
        }
        // By a field: words from A to Z, and numbers from the largest down.
        "sort" => {
            let name = args[1].text();
            let mut all = args[0].list().to_vec();
            all.sort_by(|a, b| match (a.field(&name), b.field(&name)) {
                (Value::Num(a), Value::Num(b)) => b.total_cmp(&a),
                (a, b) => a.text().to_lowercase().cmp(&b.text().to_lowercase()),
            });
            all.into_iter().collect()
        }
        // The list without this in it, or with it if it wasn't there.
        "toggle" => {
            let other = args[0].list().iter().filter(|v| **v != args[1]);
            let more = (!args[0].list().contains(&args[1])).then_some(&args[1]);
            other.chain(more).cloned().collect()
        }
        "pack" => pack(args[0].list(), n(1)),
        "pick" if matches!(args[0], Value::Map(_)) => args[0].field(&args[1].text()),
        "pick" if !args[0].list().is_empty() => {
            let list = args[0].list();
            list[(n(1).max(0.) as usize) % list.len()].clone()
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_sorted_by_words_or_by_the_largest_number() {
        let one = |name: &str, n: f64| Value::map([("name", name.into()), ("n", n.into())]);
        let all: Value = [one("bow", 2.), one("Apple", 1.), one("cake", 30.)]
            .into_iter()
            .collect();
        let names = |by: &str| -> Vec<String> {
            let sorted = call("sort", &[all.clone(), by.into()]);
            let names = sorted
                .list()
                .iter()
                .map(|v| v.field("name").text().to_string());
            names.collect()
        };
        assert_eq!(names("name"), ["Apple", "bow", "cake"]);
        assert_eq!(names("n"), ["cake", "bow", "Apple"]);
    }

    #[test]
    fn colors_come_back_from_their_tones() {
        for code in [
            "#ff0000", "#ffe14d", "#5ce27f", "#4dc3ff", "#5a6bff", "#c06bff", "#000000", "#808080",
            "#0f141b",
        ] {
            let byte = |i: usize| u8::from_str_radix(&code[i..i + 2], 16).unwrap() as f32 / 255.;
            let color = Value::Color([byte(1), byte(3), byte(5), 1.]);
            let tones = call("tones", &[color]);
            assert_eq!(&*call("code", &[call("tint", tones.list())]).text(), code);
        }
    }
}
