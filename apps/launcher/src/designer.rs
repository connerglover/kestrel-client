//! Arrange the settings pages of a shader pack without writing its file by hand.
//! Whatever else is in the file stays as it is.
use crate::library::Result;
use kestrel_interface::Value;
use kestrel_scene::shader::settings::{Control, Kind, Settings, Values};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// What the ids of the settings start with, where themes show them.
pub const START: &str = "design.";
const FILE: &str = "pack.json";
const SHIPPED: &str = include_str!("../../../shaders/kestrel/pack.json");
const LIMIT: u64 = 1 << 20;
/// Names in a setting, in the order they are written.
const ORDER: [&str; 14] = [
    "id", "name", "label", "kind", "min", "max", "step", "choices", "default", "when", "equals",
    "note", "unit", "values",
];

/// A pack whose settings are open.
pub struct Designer {
    file: PathBuf,
    doc: Json,
    page: usize,
    changed: bool,
    /// The setting that was added last.
    last: String,
}

/// Packs in the game's folder: the name of each folder and what it calls itself.
fn packs(folder: &Path) -> Vec<(String, String)> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let one = |path: PathBuf| {
        let doc = read(&path.join(FILE)).ok()?;
        let id = path.file_name()?.to_str()?.to_string();
        let name = doc["name"].as_str().unwrap_or(&id).to_string();
        Some((id, name))
    };
    let mut all: Vec<_> = all.filter_map(|f| one(f.path())).collect();
    all.sort();
    all
}
fn read(file: &Path) -> Result<Json> {
    let failed = |e: &dyn std::fmt::Display| format!("This pack can't be opened. {e}");
    if fs::metadata(file).map_err(|e| failed(&e))?.len() > LIMIT {
        return Err(failed(&"Its pack.json is too large."));
    }
    let text = fs::read_to_string(file).map_err(|e| failed(&e))?;
    let doc = serde_json::from_str(&text).map_err(|e| failed(&e))?;
    settings(&doc).map_err(|e| failed(&e))?;
    Ok(doc)
}
/// The settings the way the game reads them. Pages without a setting are left
/// out, since the game doesn't take those.
fn settings(doc: &Json) -> Result<Settings> {
    let pages: Vec<_> = { doc["pages"].as_array().into_iter().flatten() }
        .filter(|p| p["controls"].as_array().is_none_or(|c| !c.is_empty()))
        .collect();
    let all = json!({"pages": pages, "presets": doc["presets"]});
    let all: Settings = serde_json::from_value(all).map_err(|e| e.to_string())?;
    all.validate()?;
    Ok(all)
}
/// A new pack that starts with everything Kestrel's own has.
fn create(folder: &Path) -> Result<PathBuf> {
    let free = |n: &u32| !folder.join(called(*n).0).exists();
    let (id, name) = called((1..).find(free).unwrap_or(1));
    let place = folder.join(id);
    let mut doc: Json = serde_json::from_str(SHIPPED).map_err(|e| e.to_string())?;
    doc["name"] = name.into();
    let made = fs::create_dir_all(&place)
        .and_then(|()| kestrel_store::write_whole(&place.join(FILE), write(&doc).as_bytes()));
    made.map_err(|e| format!("The pack could not be made. {e}"))?;
    Ok(place)
}
fn called(n: u32) -> (String, String) {
    match n {
        1 => ("my-look".into(), "My look".into()),
        n => (format!("my-look-{n}"), format!("My look {n}")),
    }
}

/// JSON in one line, with names in a sensible order.
fn line(v: &Json) -> String {
    match v {
        Json::Array(all) => format!(
            "[{}]",
            { all.iter().map(line) }.collect::<Vec<_>>().join(", ")
        ),
        Json::Object(all) => {
            let place = |k: &str| ORDER.iter().position(|o| *o == k).unwrap_or(ORDER.len());
            let mut all: Vec<_> = all.iter().collect();
            all.sort_by_key(|(k, _)| place(k));
            let all = all
                .iter()
                .map(|(k, v)| format!("{}: {}", json!(k), line(v)));
            format!("{{{}}}", all.collect::<Vec<_>>().join(", "))
        }
        v => v.to_string(),
    }
}
/// The whole file, with a line for each setting and preset.
fn write(doc: &Json) -> String {
    let list = |all: &Json, gap: &str, one: &dyn Fn(&Json) -> String| {
        let all: Vec<_> = { all.as_array().into_iter().flatten() }
            .map(|v| format!("{gap}  {}", one(v)))
            .collect();
        format!("[\n{}\n{gap}]", all.join(",\n"))
    };
    let page = |p: &Json| {
        let controls = list(&p["controls"], "    ", &line);
        format!(
            "{{\"id\": {}, \"label\": {}, \"controls\": {controls}}}",
            p["id"], p["label"]
        )
    };
    let mut parts = vec![format!("  \"name\": {}", doc["name"])];
    for (key, v) in doc.as_object().into_iter().flatten() {
        if !["name", "pages", "presets"].contains(&&**key) {
            let v = if v.is_array() {
                list(v, "  ", &line)
            } else {
                line(v)
            };
            parts.push(format!("  {}: {v}", json!(key)));
        }
    }
    let mut full = doc["pages"].clone();
    if let Some(pages) = full.as_array_mut() {
        pages.retain(|p| p["controls"].as_array().is_some_and(|c| !c.is_empty()));
    }
    parts.push(format!("  \"pages\": {}", list(&full, "  ", &page)));
    parts.push(format!(
        "  \"presets\": {}",
        list(&doc["presets"], "  ", &line)
    ));
    format!("{{\n{}\n}}\n", parts.join(",\n"))
}

/// A name that shaders can use, made from a label and not in `taken`.
fn shader_name(label: &str, taken: &BTreeSet<String>) -> String {
    let small = label.to_lowercase();
    let parts: Vec<_> = small
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect();
    let mut name: String = parts.join("_").chars().take(40).collect();
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        name = format!("own_{name}").trim_end_matches('_').into();
    }
    // Words such as "filter" belong to the shader language itself.
    let shader = format!("struct Settings {{ {name}: f32 }}");
    if wgpu::naga::front::wgsl::parse_str(&shader).is_err() {
        name += "_set";
    }
    let numbered = |n: u32| match n {
        1 => name.clone(),
        n => format!("{name}_{n}"),
    };
    let mut all = (1..).map(numbered);
    all.find(|n| !taken.contains(n)).unwrap_or_default()
}
/// Whole numbers without a point, and no more digits than anyone asked for.
fn number(n: f64) -> Json {
    let n = (n * 1e6).round() / 1e6;
    if n.fract() == 0. && n.abs() < 1e9 {
        json!(n as i64)
    } else {
        json!(n)
    }
}
fn typed(text: &str, what: &str) -> Result<f64> {
    let n = text.trim().replace(',', ".").parse::<f64>().ok();
    n.filter(|n| n.is_finite() && n.abs() <= 1e6)
        .ok_or_else(|| format!("{what} has to be a number."))
}

/// What the dialog for a setting asks.
pub struct Wanted {
    /// Empty for a new one.
    pub id: String,
    pub label: String,
    /// `Switch`, `Slider` or `Choice`.
    pub kind: String,
    pub low: String,
    pub high: String,
    pub step: String,
    /// With commas between them.
    pub choices: String,
    /// The switch it needs, or empty.
    pub when: String,
}

impl Designer {
    pub fn open(folder: &Path, id: &str) -> Result<Self> {
        if !packs(folder).iter().any(|p| p.0 == id) {
            return Err("That pack is no longer there.".into());
        }
        let file = folder.join(id).join(FILE);
        let doc = read(&file)?;
        Ok(Self {
            file,
            doc,
            page: 0,
            changed: false,
            last: String::new(),
        })
    }
    pub fn create(folder: &Path) -> Result<Self> {
        let place = create(folder)?;
        let id = place.file_name().unwrap_or_default().to_string_lossy();
        Self::open(folder, &id)
    }
    pub fn file(&self) -> &Path {
        &self.file
    }
    pub fn save(&mut self) -> Result<()> {
        settings(&self.doc)?;
        kestrel_store::write_whole(&self.file, write(&self.doc).as_bytes())
            .map_err(|e| format!("The settings could not be saved. {e}"))?;
        self.changed = false;
        Ok(())
    }
    fn pages(&self) -> &[Json] {
        self.doc["pages"].as_array().map_or(&[], |p| p)
    }
    /// Change the file's content, unless the game could not use the result.
    fn edit(&mut self, change: impl FnOnce(&mut Json) -> Result<()>) -> Result<()> {
        let mut doc = self.doc.clone();
        change(&mut doc)?;
        settle(&mut doc);
        settings(&doc).map_err(|e| format!("That doesn't work. {e}."))?;
        self.changed |= doc != self.doc;
        self.doc = doc;
        self.page = self.page.min(self.pages().len().saturating_sub(1));
        Ok(())
    }
    pub fn show(&mut self, page: usize) {
        self.page = page.min(self.pages().len().saturating_sub(1));
    }
    pub fn add_page(&mut self, label: &str) -> Result<()> {
        let label = label.trim();
        if label.is_empty() {
            return Err("A page needs a name.".into());
        }
        let taken = self.pages().iter();
        let taken = taken.filter_map(|p| Some(p["id"].as_str()?.to_string()));
        let id = shader_name(label, &taken.collect());
        self.edit(|doc| {
            let pages = doc["pages"].as_array_mut().ok_or("It has no pages.")?;
            if pages.len() >= 16 {
                return Err("A pack can have up to 16 pages.".into());
            }
            pages.push(json!({"id": id, "label": label, "controls": []}));
            Ok(())
        })?;
        self.page = self.pages().len() - 1;
        Ok(())
    }
    /// Remove the page that shows, which has to be empty.
    pub fn remove_page(&mut self) -> Result<()> {
        let page = self.page;
        if self.controls().next().is_some() {
            return Err("Remove its settings first.".into());
        }
        self.edit(|doc| {
            let pages = doc["pages"].as_array_mut().ok_or("It has no pages.")?;
            pages.remove(page);
            Ok(())
        })
    }
    /// The settings on the page that shows.
    fn controls(&self) -> impl Iterator<Item = &Json> {
        let page = self.pages().get(self.page);
        let all = page.and_then(|p| p["controls"].as_array());
        all.into_iter().flatten()
    }
    pub fn carry(&mut self, id: &str, over: usize) -> Result<()> {
        let page = self.page;
        self.edit(|doc| {
            let all = doc["pages"][page]["controls"].as_array_mut();
            let all = all.ok_or("That page is empty.")?;
            let from = all.iter().position(|c| c["id"] == id);
            let one = all.remove(from.ok_or("That setting is no longer there.")?);
            all.insert(over.min(all.len()), one);
            Ok(())
        })
    }
    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.edit(|doc| {
            for page in doc["pages"].as_array_mut().into_iter().flatten() {
                if let Some(all) = page["controls"].as_array_mut() {
                    all.retain(|c| c["id"] != id);
                }
            }
            Ok(())
        })
    }
    /// Add a setting to the page that shows, or change one there.
    pub fn put(&mut self, wanted: &Wanted) -> Result<()> {
        let label = wanted.label.trim();
        if label.is_empty() {
            return Err("A setting needs a label.".into());
        }
        let old = self.controls().find(|c| c["id"] == wanted.id).cloned();
        let id = if old.is_some() {
            wanted.id.clone()
        } else {
            let all = self.pages().iter();
            let all = all.filter_map(|p| p["controls"].as_array()).flatten();
            let taken = all.filter_map(|c| Some(c["id"].as_str()?.to_string()));
            shader_name(label, &taken.collect())
        };
        let mut new = json!({"id": id, "label": label});
        match &*wanted.kind {
            "Slider" => {
                let low = typed(&wanted.low, "The lowest value")?;
                let high = typed(&wanted.high, "The highest value")?;
                let step = typed(&wanted.step, "The step")?;
                if low >= high {
                    return Err("The highest value has to be above the lowest.".into());
                }
                let count = (high - low) / step;
                if step <= 0. || count.round() < 1. || (count - count.round()).abs() > 1e-7 {
                    return Err("The step has to divide the range evenly.".into());
                }
                new["kind"] = "slider".into();
                for (name, n) in [("min", low), ("max", high), ("step", step)] {
                    new[name] = number(n);
                }
                new["default"] = number(low + (count / 2.).round() * step);
            }
            "Choice" => {
                let all = wanted.choices.split(',').map(str::trim);
                let all: Vec<_> = all.filter(|c| !c.is_empty()).collect();
                let different: BTreeSet<_> = all.iter().collect();
                if all.len() < 2 || different.len() != all.len() {
                    return Err("Enter at least two different choices, with commas.".into());
                }
                new["kind"] = "choice".into();
                new["default"] = all[0].into();
                new["choices"] = json!(all);
            }
            _ => {
                new["kind"] = "toggle".into();
                new["default"] = true.into();
            }
        }
        if let Some(old) = &old {
            for name in ["note", "unit", "low", "high"] {
                if let Some(v) = old.get(name) {
                    new[name] = v.clone();
                }
            }
            if fits(&new, &old["default"]) {
                new["default"] = old["default"].clone();
            }
        }
        if !wanted.when.is_empty() {
            // It may need a certain choice, which only the file itself can say.
            let same = old.as_ref().map(|o| &o["when"]);
            let same = same.filter(|w| w["id"] == *wanted.when);
            let usual = json!({"id": wanted.when, "equals": true});
            new["when"] = same.cloned().unwrap_or(usual);
        }
        let page = self.page;
        let last = if old.is_some() {
            self.last.clone()
        } else {
            id.clone()
        };
        self.edit(|doc| {
            let all = doc["pages"][page]["controls"].as_array_mut();
            let all = all.ok_or("Add a page first.")?;
            match all.iter_mut().find(|c| c["id"] == id) {
                Some(place) => *place = new,
                None => all.push(new),
            }
            Ok(())
        })?;
        self.last = last;
        Ok(())
    }
    /// Where a setting starts. The side that players see is for this.
    pub fn set(&mut self, id: &str, how: &str, value: &Value) -> Result<()> {
        let all = settings(&self.doc)?;
        let c = all.control(id).ok_or("That setting is no longer there.")?;
        let (low, high) = (c.min.unwrap_or(0.), c.max.unwrap_or(1.));
        let step = c.step.unwrap_or(1.);
        let near = |n: f64| number(low + ((n.clamp(low, high) - low) / step).round() * step);
        let new = match (c.kind, how) {
            (Kind::Toggle, _) => json!(c.default != true),
            (Kind::Choice, _) => json!(&*value.text()),
            (_, "slide") => near(low + value.num().unwrap_or(0.) * (high - low)),
            _ => near(typed(&value.text(), "The value")?),
        };
        let page = self.page;
        self.edit(|doc| {
            let all = doc["pages"][page]["controls"].as_array_mut();
            let found = { all.into_iter().flatten() }.find(|c| c["id"] == id);
            found.ok_or("That setting is no longer there.")?["default"] = new;
            Ok(())
        })
    }

    pub fn data(&self) -> Value {
        let text = |v: &Json| Value::from(v.as_str().unwrap_or_default());
        let plain = |v: &Json| match v {
            Json::Null => Value::from(""),
            Json::String(s) => Value::from(&**s),
            v => Value::from(&*v.to_string()),
        };
        let all = settings(&self.doc).ok();
        let label = |id: &str| {
            let c = all.as_ref().and_then(|a| a.control(id));
            c.map_or(id.to_string(), |c| c.label.clone())
        };
        let item = |c: &Json| {
            let kind = match c["kind"].as_str() {
                Some("toggle") => "Switch",
                Some("choice") => "Choice",
                _ => "Slider",
            };
            let choices: Vec<_> = { c["choices"].as_array().into_iter().flatten() }
                .filter_map(Json::as_str)
                .collect();
            let choices = choices.join(", ");
            let mut note = match kind {
                "Slider" => format!("Slider, {} to {}", c["min"], c["max"]),
                "Choice" => format!("Choice, {choices}"),
                _ => kind.to_string(),
            };
            if let Some(id) = c["when"]["id"].as_str() {
                note += &match &c["when"]["equals"] {
                    Json::Bool(true) => format!(", only with {} on", label(id)),
                    Json::Bool(false) => format!(", only with {} off", label(id)),
                    v => format!(
                        ", only with {} at {}",
                        label(id),
                        v.to_string().trim_matches('"')
                    ),
                };
            }
            Value::map([
                ("id", text(&c["id"])),
                ("label", text(&c["label"])),
                ("note", note.as_str().into()),
                ("kind", kind.into()),
                ("low", plain(&c["min"])),
                ("high", plain(&c["max"])),
                ("step", plain(&c["step"])),
                ("choices", choices.as_str().into()),
                ("when", text(&c["when"]["id"])),
            ])
        };
        let page = |(i, p): (usize, &Json)| {
            Value::map([
                ("name", text(&p["label"])),
                ("index", (i as f64).into()),
                ("here", (i == self.page).into()),
            ])
        };
        let shown = all.as_ref().map(|s| {
            let every = s.pages.iter().flat_map(|p| &p.controls);
            let values: Values = every.map(|c| (c.id.clone(), c.default.clone())).collect();
            let here: Vec<_> = self.controls().filter_map(|c| c["id"].as_str()).collect();
            here.into_iter()
                .filter(|id| s.enabled(id, &values))
                .filter_map(|id| s.control(id).map(shown))
                .collect()
        });
        let switches = all.iter().flat_map(|s| &s.pages).flat_map(|p| &p.controls);
        let switches = switches.filter(|c| c.kind == Kind::Toggle).map(|c| {
            Value::map([
                ("id", c.id.as_str().into()),
                ("name", format!("{} on", c.label).as_str().into()),
            ])
        });
        Value::map([
            ("open", true.into()),
            ("name", text(&self.doc["name"])),
            ("changed", self.changed.into()),
            ("last", self.last.as_str().into()),
            ("page", text(&self.pages()[self.page]["label"])),
            ("pages", self.pages().iter().enumerate().map(page).collect()),
            ("items", self.controls().map(item).collect()),
            ("shows", shown.unwrap_or_else(|| Value::from_iter([]))),
            ("switches", switches.collect()),
        ])
    }
}
/// What themes see while no pack is open.
pub fn data(folder: &Path) -> Value {
    let one = |(id, name): (String, String)| {
        Value::map([("id", id.as_str().into()), ("name", name.as_str().into())])
    };
    Value::map([
        ("open", false.into()),
        ("packs", packs(folder).into_iter().map(one).collect()),
    ])
}
/// A setting as the player will see it.
fn shown(c: &Control) -> Value {
    let n = c.default.as_f64().unwrap_or(0.);
    let (low, high) = (c.min.unwrap_or(0.), c.max.unwrap_or(1.));
    let text = match &c.default {
        Json::String(s) => s.clone(),
        Json::Bool(_) => String::new(),
        v => format!("{v}{}", c.unit.as_deref().unwrap_or_default()),
    };
    let choices = c.choices.iter().flatten();
    Value::map([
        ("id", format!("{START}{}", c.id).as_str().into()),
        ("label", c.label.as_str().into()),
        ("note", c.note.as_deref().unwrap_or_default().into()),
        (
            "kind",
            match c.kind {
                Kind::Toggle => "toggle",
                Kind::Choice => "choice",
                _ => "slider",
            }
            .into(),
        ),
        ("on", (c.default == true).into()),
        ("text", text.as_str().into()),
        ("at", ((n - low) / (high - low)).into()),
        ("step", (c.step.unwrap_or(1.) / (high - low)).into()),
        ("choices", choices.map(|c| Value::from(&**c)).collect()),
    ])
}
fn fits(control: &Json, value: &Json) -> bool {
    let c = serde_json::from_value::<Control>(control.clone());
    c.is_ok_and(|c| c.accepts(value))
}
/// Presets and conditions may still speak of settings that are gone or different.
fn settle(doc: &mut Json) {
    let pages = doc["pages"].as_array().into_iter().flatten();
    let all: Vec<_> = pages
        .filter_map(|p| p["controls"].as_array())
        .flatten()
        .cloned()
        .collect();
    let known = |id: &Json, value: &Json| all.iter().any(|c| c["id"] == *id && fits(c, value));
    for preset in doc["presets"].as_array_mut().into_iter().flatten() {
        if let Some(values) = preset["values"].as_object_mut() {
            values.retain(|id, v| known(&json!(id), v));
        }
    }
    for page in doc["pages"].as_array_mut().into_iter().flatten() {
        for c in page["controls"].as_array_mut().into_iter().flatten() {
            let when = &c["when"];
            if !when.is_null()
                && !known(&when["id"], &when["equals"])
                && let Some(c) = c.as_object_mut()
            {
                c.remove("when");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(label: &str, kind: &str) -> Wanted {
        let word = |s: &str| s.to_string();
        Wanted {
            id: String::new(),
            label: word(label),
            kind: word(kind),
            low: word("0"),
            high: word("1"),
            step: word("0.1"),
            choices: word("Low, High"),
            when: String::new(),
        }
    }

    #[test]
    fn a_pack_keeps_everything_while_its_settings_change() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = Designer::create(dir.path()).unwrap();
        let before: Json = serde_json::from_str(SHIPPED).unwrap();
        let on_disk = |d: &Designer| read(d.file()).unwrap();
        assert_eq!(on_disk(&d)["pages"], before["pages"]);
        assert_eq!(on_disk(&d)["presets"], before["presets"]);

        // Something Kestrel doesn't show has to survive.
        d.doc["passes"] = json!([{"name": "tint", "file": "tint.wgsl", "after": "finish"}]);
        d.carry("fov", 2).unwrap();
        d.add_page("My weather").unwrap();
        d.put(&wanted("Filter", "Switch")).unwrap();
        let mut more = wanted("Rain on glass", "Slider");
        more.when = "filter_set".into();
        d.put(&more).unwrap();
        d.put(&wanted("Rain on glass", "Choice")).unwrap();
        d.set("rain_on_glass", "slide", &0.33.into()).unwrap();
        d.save().unwrap();
        let now = on_disk(&d);
        assert_eq!(now["pages"][0]["controls"][2]["id"], "fov");
        assert_eq!(now["passes"][0]["name"], "tint");
        let own = &now["pages"].as_array().unwrap().last().unwrap()["controls"];
        assert_eq!(own[0]["id"], "filter_set");
        assert_eq!(own[1]["default"], json!(0.3));
        assert_eq!(own[1]["when"], json!({"id": "filter_set", "equals": true}));
        assert_eq!(own[2]["id"], "rain_on_glass_2");

        // What depends on a setting that goes is freed from it.
        d.remove("filter_set").unwrap();
        d.show(1);
        d.remove("shadows").unwrap();
        d.save().unwrap();
        let text = fs::read_to_string(d.file()).unwrap();
        assert!(!text.contains("filter_set") && !text.contains("\"shadows\""));
    }

    #[test]
    fn mistakes_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = Designer::create(dir.path()).unwrap();
        let before = d.doc.clone();
        let mut odd = wanted("Odd", "Slider");
        odd.step = "0.3".into();
        assert!(d.put(&odd).unwrap_err().contains("divide"));
        odd.low = "many".into();
        assert!(d.put(&odd).unwrap_err().contains("number"));
        let mut one = wanted("One", "Choice");
        one.choices = "Only".into();
        assert!(d.put(&one).is_err() && d.put(&wanted(" ", "Switch")).is_err());
        assert!(d.remove_page().is_err() && d.add_page("").is_err());
        assert!(d.doc == before && !d.changed);
        // A second pack gets its own folder, and other folders can't be opened.
        Designer::create(dir.path()).unwrap();
        assert_eq!(packs(dir.path()).len(), 2);
        assert!(Designer::open(&dir.path().join("my-look"), "..").is_err());
    }
}
