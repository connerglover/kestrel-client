//! What the right panel shows about the selected element, a used part or the theme.
use crate::{
    Editor,
    source::{Doc, Result, Splice, leaves, number, quote, sorted},
};
use kestrel_interface::{
    Ui, Value,
    syntax::{self, Thing},
    ui::Layer,
};

/// One value that can be changed.
#[derive(Clone, Debug, Default)]
pub struct Field {
    /// What `write` needs to find it again.
    pub id: String,
    pub label: String,
    pub kind: &'static str,
    pub text: String,
    pub color: Option<[f32; 4]>,
    pub on: bool,
    pub choices: Vec<(String, String)>,
    /// The tests that lead to this value, when there are several.
    pub when: String,
    /// The file says so, instead of this being what it comes to by itself.
    pub set: bool,
}
pub type Group = (String, Vec<Field>);

impl Field {
    fn value(&self) -> Value {
        let choices = self.choices.iter().map(|(v, name)| {
            let here = *v == self.text;
            Value::map([
                ("value", v.as_str().into()),
                ("name", name.as_str().into()),
                ("here", here.into()),
            ])
        });
        Value::map([
            ("id", self.id.as_str().into()),
            ("label", self.label.as_str().into()),
            ("kind", self.kind.into()),
            ("text", self.text.as_str().into()),
            ("color", self.color.map_or(Value::Null, Value::Color)),
            ("on", self.on.into()),
            ("choices", choices.collect()),
            ("when", self.when.as_str().into()),
            ("set", self.set.into()),
        ])
    }
}
/// Fields for the panel, with two short ones on a line.
pub fn shown(groups: &[Group]) -> Value {
    let lines = |fields: &[Field]| {
        let mut out: Vec<Vec<Value>> = Vec::new();
        let mut half = false;
        for f in fields {
            let short = f.kind == "num" && f.when.is_empty() && f.text.len() < 7;
            if short && half {
                if let Some(line) = out.last_mut() {
                    line.push(f.value());
                }
                half = false;
            } else {
                out.push(vec![f.value()]);
                half = short;
            }
        }
        out.into_iter()
            .map(|l| l.into_iter().collect())
            .collect::<Value>()
    };
    let list = groups
        .iter()
        .filter(|g| !g.1.is_empty())
        .map(|(name, fields)| {
            Value::map([
                ("id", name.as_str().into()),
                ("name", name.as_str().into()),
                ("lines", lines(fields)),
            ])
        });
    list.collect()
}

pub fn hex([r, g, b, a]: [f32; 4]) -> String {
    let n = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let mut out = format!("#{:02x}{:02x}{:02x}", n(r), n(g), n(b));
    if n(a) < 255 {
        out += &format!("{:02x}", n(a));
    }
    out
}

fn sentence(tests: &[String]) -> String {
    let mut out = tests.join(", ");
    if let Some(first) = out.get(..1) {
        let first = first.to_uppercase();
        out.replace_range(..1, &first);
    }
    out
}

/// One field for each value in a formula.
fn split(ui: &mut Ui, id: &str, label: &str, kind: &'static str, value: &str) -> Vec<Field> {
    let all = leaves(value);
    let one = all.len() == 1;
    let fields = all.into_iter().enumerate().map(|(n, (tests, at))| {
        let raw = &value[at];
        let plain = syntax::plain(raw);
        let text = match (&plain, kind) {
            (Some(Value::Text(t)), _) => t.to_string(),
            (_, "text") => format!("={raw}"),
            _ => raw.to_string(),
        };
        Field {
            id: format!("{id}#{n}"),
            label: label.into(),
            kind,
            color: if kind == "color" {
                ui.work_out(raw).color()
            } else {
                None
            },
            on: ui.work_out(raw).truthy(),
            text,
            when: if one { String::new() } else { sentence(&tests) },
            set: true,
            ..Default::default()
        }
    });
    fields.collect()
}

fn options(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(v, n)| (v.to_string(), n.to_string()))
        .collect()
}
const STAY: &[(&str, &str)] = &[("start", "Start"), ("center", "Middle"), ("end", "End")];

impl Editor {
    fn prop(
        &self,
        ui: &mut Ui,
        layer: &Layer,
        name: &str,
        label: &str,
        kind: &'static str,
    ) -> Vec<Field> {
        let doc = &self.draft.now;
        let id = format!("p:{name}");
        let found = doc
            .find(layer.at)
            .and_then(|i| doc.prop_at(i, name, ui.layer_source(layer, name)));
        if let Some(p) = found {
            let value = doc.part_of(&doc.value(p)).to_string();
            let mut fields = split(ui, &id, label, kind, &value);
            // The one in use shows what it really comes to.
            if let [one] = &mut fields[..]
                && kind == "color"
            {
                one.color = ui.layer_value(layer, name).color();
            }
            return fields;
        }
        let now = ui.layer_value(layer, name);
        let text = match &now {
            Value::Color(c) => hex(*c),
            Value::Num(n) => number(*n),
            v => v.text().to_string(),
        };
        vec![Field {
            id: format!("{id}#0"),
            label: label.into(),
            kind,
            on: now.truthy(),
            color: now.color(),
            text,
            ..Default::default()
        }]
    }
    /// A property with a few set answers. Formulas stay as they are.
    fn choice(
        &self,
        ui: &mut Ui,
        layer: &Layer,
        name: &str,
        label: &str,
        list: &[(&str, &str)],
        first: &str,
    ) -> Vec<Field> {
        let mut fields = self.prop(ui, layer, name, label, "choice");
        for f in &mut fields {
            if f.text.is_empty() {
                f.text = first.into();
            }
            if list.iter().any(|l| l.0 == f.text) || !f.set {
                f.choices = options(list);
            } else {
                f.kind = "num";
            }
        }
        fields
    }

    pub fn fields(&self, ui: &mut Ui, layer: &Layer) -> Vec<Group> {
        let doc = &self.draft.now;
        let Some(i) = doc.find(layer.at) else {
            return Vec::new();
        };
        if let Thing::Part { name, args } = &doc.spots()[i].what {
            let params = doc.definition(name).map(|d| match &doc.spots()[d].what {
                Thing::Definition { params, .. } => params.clone(),
                _ => Vec::new(),
            });
            let list = params.unwrap_or_default().into_iter().zip(args).enumerate();
            let fields = list.flat_map(|(n, (param, at))| {
                let value = doc.part_of(at).to_string();
                let kind = match syntax::plain(&value) {
                    Some(Value::Num(_)) => "num",
                    Some(Value::Bool(_)) => "switch",
                    Some(Value::Color(_)) => "color",
                    _ => match ui.work_out(&value) {
                        Value::Color(_) => "color",
                        _ => "text",
                    },
                };
                split(
                    ui,
                    &format!("a:{n}"),
                    &sentence(&[param.replace('_', " ")]),
                    kind,
                    &value,
                )
            });
            return vec![("Settings".into(), fields.collect())];
        }
        let (frame, area, scale) = ui.layer_frame(layer);
        let free = ui.layer_value(layer, "absolute").truthy();
        let written = syntax::PROPS
            .iter()
            .filter(|p| ui.layer_source(layer, p).is_some());
        let written: Vec<&str> = written.copied().collect();
        let has = |name: &str| written.contains(&name);
        let (text, icon, image, input) = (
            layer.kind == "text",
            layer.kind == "icon",
            layer.kind == "image",
            layer.kind == "input",
        );
        let holder = !(text || icon || image || input);
        let simple = |id: &str, label: &str, kind, text: String| Field {
            id: id.into(),
            label: label.into(),
            kind,
            text,
            set: true,
            ..Default::default()
        };

        let mut place = Vec::new();
        if free {
            place.push(simple(
                "x",
                "X",
                "num",
                number(f64::from((layer.area.x - area.x) / scale).round()),
            ));
            place.push(simple(
                "y",
                "Y",
                "num",
                number(f64::from((layer.area.y - area.y) / scale).round()),
            ));
            let held = |near: &str, far: &str, by: &str| match (has(near), has(far)) {
                (true, true) => "both",
                (false, true) => "far",
                _ if matches!(ui.layer_value(layer, by), Value::Percent(_)) => "middle",
                _ => "near",
            };
            let mut x = simple(
                "hold_x",
                "Hold",
                "choice",
                held("left", "right", "x").into(),
            );
            x.choices = options(&[
                ("near", "Left"),
                ("middle", "Middle"),
                ("far", "Right"),
                ("both", "Both"),
            ]);
            let mut y = simple("hold_y", "", "choice", held("top", "bottom", "y").into());
            y.choices = options(&[
                ("near", "Top"),
                ("middle", "Middle"),
                ("far", "Bottom"),
                ("both", "Both"),
            ]);
            place.extend([x, y]);
        }
        place.push(Field {
            on: free,
            ..simple("free", "Free position", "switch", String::new())
        });

        let mut size = Vec::new();
        for (id, prop, label, own) in [
            ("w", "width", "W", layer.area.w),
            ("h", "height", "H", layer.area.h),
        ] {
            let mut f = self.prop(ui, layer, prop, label, "num").remove(0);
            if !f.set || !f.when.is_empty() {
                f.text = number(f64::from(own / layer.scale.max(0.01)).round());
                f.when.clear();
            }
            f.id = id.into();
            size.push(f);
        }
        for (id, along, prop, label) in [
            ("mode_w", frame == "row", "width", "Width"),
            ("mode_h", frame != "row", "height", "Height"),
        ] {
            let value = ui.layer_value(layer, prop);
            let grown = ui.layer_value(layer, "grow").num().unwrap_or(0.) > 0.;
            let stretched = !along
                && !free
                && matches!(ui.layer_value(layer, "self"), Value::Null)
                && self.parent_value(ui, layer, "align").text().is_empty();
            let mode = match value {
                _ if along && grown => "fill",
                Value::Percent(100.) => "fill",
                Value::Null if stretched => "fill",
                Value::Null => "fit",
                _ => "fixed",
            };
            let mut f = simple(id, label, "choice", mode.into());
            f.choices = options(&[("fixed", "Fixed"), ("fill", "Fill"), ("fit", "Fit")]);
            size.push(f);
        }

        let mut inside = Vec::new();
        if holder {
            let mut way = simple(
                "kind",
                "Direction",
                "choice",
                if layer.kind == "row" { "row" } else { "column" }.into(),
            );
            way.choices = options(&[("column", "Down"), ("row", "Across")]);
            inside.push(way);
            let (along, cross) = (["Across", "Down"], ["Down", "Across"]);
            let name = usize::from(layer.kind != "row");
            inside.extend(self.choice(
                ui,
                layer,
                "justify",
                along[name],
                &[STAY[0], STAY[1], STAY[2], ("between", "Spread")],
                "start",
            ));
            inside.extend(self.choice(
                ui,
                layer,
                "align",
                cross[name],
                &[STAY[0], STAY[1], STAY[2], ("stretch", "Fill")],
                "stretch",
            ));
            inside.extend(self.prop(ui, layer, "gap", "Gap", "num"));
            inside.extend(self.prop(ui, layer, "padding", "Padding", "num"));
            for (name, label) in [
                ("wrap", "Wrap to more lines"),
                ("clip", "Cut off what sticks out"),
                ("scroll", "Scroll"),
            ] {
                inside.extend(self.prop(ui, layer, name, label, "switch"));
            }
        }

        let mut words = Vec::new();
        if text {
            words.extend(self.prop(ui, layer, "text", "Text", "text"));
        }
        if input {
            words.extend(self.prop(ui, layer, "placeholder", "Hint", "text"));
        }
        if text || input || has("size") || has("weight") {
            words.extend(self.prop(ui, layer, "size", "Size", "num"));
            words.extend(self.prop(ui, layer, "weight", "Weight", "num"));
        }
        if text {
            words.extend(self.prop(ui, layer, "line", "Line", "num"));
            words.extend(self.prop(ui, layer, "spacing", "Spacing", "num"));
            words.extend(self.choice(
                ui,
                layer,
                "text_align",
                "Side",
                &[("left", "Left"), ("center", "Middle"), ("right", "Right")],
                "left",
            ));
            words.extend(self.prop(ui, layer, "wrap", "Wrap to more lines", "switch"));
        }
        if text || input || icon || has("color") {
            words.extend(self.prop(ui, layer, "color", "Color", "color"));
        }
        let mut picture = Vec::new();
        if icon {
            picture.extend(self.prop(ui, layer, "path", "Shape", "text"));
            picture.extend(self.prop(ui, layer, "stroke", "Line", "num"));
        }
        if image {
            picture.extend(self.prop(ui, layer, "source", "File", "text"));
            picture.extend(self.choice(
                ui,
                layer,
                "fit",
                "Fit",
                &[("cover", "Fill"), ("contain", "Whole")],
                "cover",
            ));
            picture.extend(self.prop(ui, layer, "zoom", "Zoom", "num"));
        }

        let mut look = Vec::new();
        if holder || has("fill") {
            look.extend(self.prop(ui, layer, "fill", "Fill", "color"));
        }
        for (name, label, kind) in LOOKS {
            if has(name) {
                look.extend(self.prop(ui, layer, name, label, kind));
            }
        }
        if !text && !icon {
            look.extend(self.prop(ui, layer, "radius", "Corners", "num"));
        }
        for (name, label) in [("opacity", "Opacity"), ("scale", "Scale")] {
            let mut fields = self.prop(ui, layer, name, label, "num");
            if !fields[0].set && fields[0].text.is_empty() {
                fields[0].text = "1".into();
            }
            look.extend(fields);
        }

        let mut use_ = self.prop(ui, layer, "label", "Name", "text");
        use_[0].label = "Spoken name".into();
        if holder {
            let on = doc
                .kids(i)
                .find(|k| matches!(&doc.spots()[*k].what, Thing::On { event: "click", .. }));
            let body = on.map(|k| match &doc.spots()[k].what {
                Thing::On { inner, .. } => doc.part_of(inner).trim().to_string(),
                _ => String::new(),
            });
            let body = body.unwrap_or_default();
            let kind = if body.contains('\n') { "note" } else { "code" };
            use_.push(simple("click", "When clicked", kind, body));
        }
        let spread = self.prop(ui, layer, "margin", "Margin", "num");
        size.extend(spread);
        vec![
            ("Position".into(), place),
            ("Size".into(), size),
            ("Contents".into(), inside),
            ("Text".into(), words),
            ("Picture".into(), picture),
            ("Look".into(), look),
            ("Use".into(), use_),
        ]
    }

    /// The theme's own colors and numbers.
    pub fn theme_fields(&self, ui: &mut Ui) -> Vec<Group> {
        let doc = &self.draft.now;
        let (mut colors, mut numbers) = (Vec::new(), Vec::new());
        for spot in doc.spots().iter().filter(|s| s.depth == 0) {
            let Thing::Let { name, value } = &spot.what else {
                continue;
            };
            let (list, kind) = match ui.named(name) {
                Value::Color(_) => (&mut colors, "color"),
                Value::Num(_) => (&mut numbers, "num"),
                _ => continue,
            };
            let value = doc.part_of(value).to_string();
            let label = sentence(&[name.replace('_', " ")]);
            list.extend(split(ui, &format!("l:{name}"), &label, kind, &value));
        }
        vec![("Colors".into(), colors), ("Numbers".into(), numbers)]
    }

    /// Put a new value where a field came from, in everything that is selected.
    pub fn write(&mut self, id: &str, text: &str) -> Result<()> {
        let doc = &self.draft.now;
        let (id, leaf) = id.rsplit_once('#').unwrap_or((id, "0"));
        let leaf: usize = leaf.parse().unwrap_or(0);
        let place = |doc: &Doc, all: std::ops::Range<usize>, own: bool| -> Splice {
            let list = leaves(doc.part_of(&all));
            match list.get(leaf).filter(|_| own) {
                Some((_, at)) => (all.start + at.start..all.start + at.end, text.into()),
                None => (all, text.into()),
            }
        };
        let mut splices = Vec::new();
        match id.split_once(':') {
            Some(("p", name)) => {
                let last = doc.picked.len().saturating_sub(1);
                for (n, at) in doc.picked.iter().enumerate() {
                    let Some(i) = doc.find(*at) else { continue };
                    if !matches!(doc.spots()[i].what, Thing::Element { .. }) {
                        continue;
                    }
                    let from = self.source(n, name);
                    if text.is_empty() {
                        splices.extend(doc.unset(i, name, from));
                    } else if let Some(p) = doc.prop_at(i, name, from) {
                        splices.push(place(doc, doc.value(p), n == last));
                    } else {
                        splices.push(doc.set(i, name, None, text));
                    }
                }
            }
            Some(("a", n)) => {
                let i = doc.picked.last().and_then(|at| doc.find(*at));
                if let Some(Thing::Part { args, .. }) = i.map(|i| &doc.spots()[i].what)
                    && let Some(at) = n.parse().ok().and_then(|n: usize| args.get(n))
                {
                    splices.push(place(doc, at.clone(), true));
                }
            }
            Some(("l", wanted)) => {
                let found = doc.spots().iter().find_map(|s| match &s.what {
                    Thing::Let { name, value } if s.depth == 0 && **name == *wanted => Some(value),
                    _ => None,
                });
                splices.extend(found.map(|at| place(doc, at.clone(), true)));
            }
            _ => {}
        }
        splices.dedup();
        self.change(&sorted(splices))
    }

    /// What someone typed into a field, as the theme language writes it.
    pub fn written(kind: &str, text: &str) -> String {
        let text = text.trim();
        match kind {
            "text" => match text.strip_prefix('=') {
                Some(formula) => formula.trim().into(),
                None => quote(text),
            },
            "color" => {
                let bare =
                    matches!(text.len(), 3 | 6 | 8) && text.chars().all(|c| c.is_ascii_hexdigit());
                if bare {
                    format!("#{text}")
                } else {
                    text.into()
                }
            }
            _ => text.strip_suffix("px").unwrap_or(text).trim().into(),
        }
    }
}

/// Looks that only show once an element has them.
pub const LOOKS: [(&str, &str, &str); 9] = [
    ("fill2", "Fades to", "color"),
    ("angle", "Angle", "num"),
    ("border", "Border", "num"),
    ("border_color", "Border color", "color"),
    ("shadow", "Shadow", "num"),
    ("shadow_y", "Shadow down", "num"),
    ("shadow_color", "Shadow color", "color"),
    ("glass", "Glass", "num"),
    ("saturate", "Glass color", "num"),
];
/// What the add buttons put in.
type Add = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);
pub const ADDS: [Add; 4] = [
    (
        "border",
        "Border",
        &[("border", "1"), ("border_color", "#ffffff40")],
    ),
    (
        "shadow",
        "Shadow",
        &[
            ("shadow", "18"),
            ("shadow_y", "6"),
            ("shadow_color", "#00000066"),
        ],
    ),
    ("glass", "Glass", &[("glass", "24")]),
    ("fill2", "Fade", &[("fill2", "#ffffff00"), ("angle", "180")]),
];
