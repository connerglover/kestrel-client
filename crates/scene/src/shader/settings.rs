//! Ordered, declarative video settings. The pack reader limits input bytes.
//! Interpret controls only after validation. A disabled control keeps its
//! selection so switching a parent off and on never destroys an edit.
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_CONTROLS: usize = 128;
pub type Values = BTreeMap<String, Value>;

// Serde's derived struct reader accepts positional arrays as well as objects.
// The single struct variant requires named fields even in nested conditions.
macro_rules! record {
    ($name:ident { $($(#[$attr:meta])* $field:ident: $ty:ty,)+ }) => {
        #[derive(Clone, Debug)]
        pub struct $name { $(pub $field: $ty,)+ }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
                #[derive(Deserialize)]
                #[serde(untagged, deny_unknown_fields)]
                enum Object { Fields { $($(#[$attr])* $field: $ty,)+ } }
                let Object::Fields { $($field,)+ } = Object::deserialize(de)?;
                Ok(Self { $($field,)+ })
            }
        }
    };
}

record!(Settings {
    #[serde(deserialize_with = "list::<_, _, 16>")]
    pages: Vec<Page>,
    #[serde(deserialize_with = "list::<_, _, 32>")]
    presets: Vec<Preset>,
});

record!(Page {
    id: String,
    label: String,
    #[serde(deserialize_with = "list::<_, _, MAX_CONTROLS>")]
    controls: Vec<Control>,
});

record!(Preset {
    id: String,
    label: String,
    #[serde(deserialize_with = "read_values")]
    values: Values,
});

record!(Condition {
    id: String,
    equals: Value,
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Toggle,
    Slider,
    Number,
    Choice,
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        match String::deserialize(de)?.as_str() {
            "toggle" => Ok(Self::Toggle),
            "slider" => Ok(Self::Slider),
            "number" => Ok(Self::Number),
            "choice" => Ok(Self::Choice),
            _ => Err(D::Error::custom("unknown setting kind")),
        }
    }
}

record!(Control {
    id: String,
    label: String,
    kind: Kind,
    default: Value,
    #[serde(default, deserialize_with = "present")]
    min: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    max: Option<f64>,
    #[serde(default, deserialize_with = "present")]
    step: Option<f64>,
    #[serde(default, deserialize_with = "choices")]
    choices: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    when: Option<Condition>,
    /// One sentence under the label.
    #[serde(default, deserialize_with = "present")]
    note: Option<String>,
    /// Follows the number, such as "%" or " blocks".
    #[serde(default, deserialize_with = "present")]
    unit: Option<String>,
    /// Shown instead of the lowest and the highest number.
    #[serde(default, deserialize_with = "present")]
    low: Option<String>,
    #[serde(default, deserialize_with = "present")]
    high: Option<String>,
});

fn choices<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Vec<String>>, D::Error> {
    list::<_, _, 64>(de).map(Some)
}

fn list<'de, D: Deserializer<'de>, T: Deserialize<'de>, const MAX: usize>(
    de: D,
) -> Result<Vec<T>, D::Error> {
    struct Items<T, const MAX: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Items<T, MAX> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {MAX} settings entries")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut items = Vec::new();
            while let Some(item) = seq.next_element()? {
                if items.len() == MAX {
                    return Err(A::Error::custom("excessive settings entries"));
                }
                items.push(item);
            }
            Ok(items)
        }
    }
    de.deserialize_seq(Items::<T, MAX>(std::marker::PhantomData))
}

// Distinguish omissions from explicit null.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

// A normal map silently replaces earlier assignments to the same control.
fn read_values<'de, D: Deserializer<'de>>(de: D) -> Result<Values, D::Error> {
    struct Assignments;
    impl<'de> Visitor<'de> for Assignments {
        type Value = Values;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a map of unique setting IDs to values")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Values, A::Error> {
            let mut values = Values::new();
            while let Some((id, value)) = map.next_entry()? {
                if values.len() == MAX_CONTROLS || values.insert(id, value).is_some() {
                    return Err(A::Error::custom("too many or duplicate preset settings"));
                }
            }
            Ok(values)
        }
    }
    de.deserialize_map(Assignments)
}

fn valid_id(s: &str) -> bool {
    s.len() <= 48
        && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn valid_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.trim() == s
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

impl Control {
    fn valid_spec(&self) -> bool {
        let words = [&self.note, &self.low, &self.high];
        let unit = self.unit.as_deref().is_none_or(|u| valid_label(u.trim()));
        unit && words.into_iter().flatten().all(|w| valid_label(w)) && self.valid_kind()
    }

    fn valid_kind(&self) -> bool {
        match (self.kind, self.min, self.max, self.step, &self.choices) {
            (Kind::Toggle, None, None, None, None) => true,
            (Kind::Choice, None, None, None, Some(options)) => {
                let mut seen = BTreeSet::new();
                (1..=64).contains(&options.len())
                    && options.iter().all(|s| valid_label(s) && seen.insert(s))
            }
            (Kind::Slider | Kind::Number, Some(lo), Some(hi), Some(step), None) => {
                // Limit authoring precision to values the renderer can distinguish.
                let count = (hi - lo) / step;
                lo >= -1e9
                    && hi <= 1e9
                    && lo < hi
                    && step >= 1e-6
                    && step > lo.abs().max(hi.abs()) * f32::EPSILON as f64
                    && (1.0..=1_000_000.).contains(&count.round())
                    && (count - count.round()).abs() <= 1e-7
            }
            _ => false,
        }
    }

    fn tick(&self, value: &Value) -> Option<f64> {
        let v = value.as_f64()?;
        let tick = (v - self.min?) / self.step?;
        ((self.min?..=self.max?).contains(&v) && (tick - tick.round()).abs() <= 1e-7)
            .then_some(tick.round())
    }

    pub fn accepts(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Toggle => value.is_boolean(),
            Kind::Choice => value.as_str().is_some_and(|s| {
                self.choices
                    .as_ref()
                    .is_some_and(|v| v.iter().any(|c| c == s))
            }),
            Kind::Slider | Kind::Number => self.tick(value).is_some(),
        }
    }
}

impl Settings {
    fn controls(&self) -> impl Iterator<Item = &Control> {
        self.pages.iter().flat_map(|page| &page.controls)
    }

    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls().find(|c| c.id == id)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=16).contains(&self.pages.len()) || !(1..=32).contains(&self.presets.len()) {
            return Err("Expected 1–16 pages and 1–32 presets".into());
        }
        let mut pages = BTreeSet::new();
        let mut controls = BTreeMap::new();
        for page in &self.pages {
            if !valid_id(&page.id)
                || !pages.insert(&page.id)
                || !valid_label(&page.label)
                || page.controls.is_empty()
            {
                return Err("Invalid, empty or duplicate settings page".into());
            }
            for c in &page.controls {
                if !valid_id(&c.id)
                    || controls.len() == MAX_CONTROLS
                    || controls.insert(c.id.as_str(), c).is_some()
                {
                    return Err("Invalid, duplicate or excessive control IDs".into());
                }
                if !valid_label(&c.label) || !c.valid_spec() || !c.accepts(&c.default) {
                    return Err(format!(
                        "Invalid control definition or default for {}",
                        c.id
                    ));
                }
            }
        }
        for c in self.controls() {
            let mut ancestor = c;
            let mut remaining = controls.len();
            while let Some(condition) = &ancestor.when {
                remaining -= 1;
                if remaining == 0 {
                    return Err(format!("Dependency cycle for {}", c.id));
                }
                ancestor = controls
                    .get(condition.id.as_str())
                    .ok_or_else(|| format!("Unknown dependency for {}", c.id))?;
                if !ancestor.accepts(&condition.equals) {
                    return Err(format!("Invalid dependency value for {}", c.id));
                }
            }
        }
        let mut presets = BTreeSet::new();
        for preset in &self.presets {
            if !valid_id(&preset.id) || !presets.insert(&preset.id) || !valid_label(&preset.label) {
                return Err("Invalid or duplicate preset".into());
            }
            self.check_values(&preset.values)?;
        }
        Ok(())
    }

    fn check_values(&self, values: &Values) -> Result<(), String> {
        for (id, v) in values {
            let c = self.control(id).ok_or("Unknown shader control")?;
            if !c.accepts(v) {
                return Err(format!("Invalid setting for {id}"));
            }
        }
        Ok(())
    }

    /// Presets override defaults. Explicit edits take precedence over the preset.
    pub fn resolve(&self, preset: &str, overrides: &Values) -> Result<Values, String> {
        self.validate()?;
        let selected = self
            .presets
            .iter()
            .find(|p| p.id == preset)
            .ok_or("Unknown shader preset")?;
        self.check_values(overrides)?;
        let mut values: Values = self
            .controls()
            .map(|c| (c.id.clone(), c.default.clone()))
            .collect();
        values.extend(selected.values.clone());
        values.extend(overrides.clone());
        Ok(values)
    }

    /// Query the dependency chain against values returned by resolve().
    pub fn enabled(&self, id: &str, values: &Values) -> bool {
        let Some(mut c) = self.control(id) else {
            return false;
        };
        for _ in 0..MAX_CONTROLS {
            let Some(condition) = &c.when else {
                return true;
            };
            let Some(value) = values.get(&condition.id) else {
                return false;
            };
            let Some(parent) = self.control(&condition.id) else {
                return false;
            };
            let matches = match parent.kind {
                Kind::Number | Kind::Slider => parent
                    .tick(value)
                    .is_some_and(|tick| Some(tick) == parent.tick(&condition.equals)),
                _ => *value == condition.equals,
            };
            if !matches {
                return false;
            }
            c = parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Settings {
        serde_json::from_value(json!({
            "pages": [
                {"id":"color","label":"Color","controls":[
                    {"id":"grading","label":"Color grading","kind":"toggle","default":true},
                    {"id":"gain","label":"Gain","kind":"slider","min":0,"max":2,"step":0.1,"default":1,
                        "when":{"id":"grading","equals":true}}
                ]},
                {"id":"advanced","label":"Advanced","controls":[
                    {"id":"style","label":"Style","kind":"choice","choices":["cool","warm"],"default":"warm",
                        "when":{"id":"gain","equals":0.3}},
                    {"id":"count","label":"Count","kind":"number","min":1,"max":8,"step":1,"default":4,
                        "when":{"id":"style","equals":"cool"}}
                ]}
            ],
            "presets":[
                {"id":"balanced","label":"Balanced","values":{}},
                {"id":"low","label":"Low","values":{"gain":0.3,"style":"cool","count":2}}
            ]
        })).unwrap()
    }

    #[test]
    fn retains_author_order_and_chained_values_while_hidden() {
        let settings = fixture();
        assert_eq!(settings.pages[1].controls[0].id, "style");
        assert_eq!(settings.presets[0].id, "balanced");
        let mut edits =
            Values::from([("grading".into(), json!(false)), ("count".into(), json!(7))]);
        let low = settings.resolve("low", &edits).unwrap();
        assert_eq!(low["count"], 7);
        assert_eq!(low["style"], "cool");
        assert!(!settings.enabled("count", &low));
        edits.remove("grading");
        edits.insert("gain".into(), json!(0.1 + 0.2));
        let enabled = settings.resolve("low", &edits).unwrap();
        assert!(settings.enabled("count", &enabled));
        assert_eq!(enabled["count"], 7);
        assert!(!settings.enabled("unknown", &enabled));
        let defaults = settings.resolve("balanced", &Values::new()).unwrap();
        assert_eq!(defaults["count"], 4);
        assert!(!settings.enabled("style", &defaults));
    }

    #[test]
    fn rejects_stale_or_invalid_edits_and_unused_broken_presets() {
        let mut settings = fixture();
        assert!(settings.resolve("unknown", &Values::new()).is_err());
        for (key, value) in [
            ("gain", json!(0.05)),
            ("gain", json!(-0.1)),
            ("gain", json!(2.1)),
            ("grading", json!("true")),
            ("count", json!(4.25)),
            ("style", json!("hot")),
            ("ghost", json!(true)),
            ("count", json!(null)),
        ] {
            let edits = Values::from([(key.into(), value)]);
            assert!(settings.resolve("balanced", &edits).is_err());
        }
        settings.presets[1].values.insert("count".into(), json!(10));
        assert!(settings.resolve("balanced", &Values::new()).is_err());
    }

    #[test]
    fn rejects_broken_dependencies_and_inconsistent_control_domains() {
        for condition in [
            json!({"id":"grading","equals":true}),
            json!({"id":"count","equals":4}),
            json!({"id":"missing","equals":true}),
            json!({"id":"style","equals":1}),
        ] {
            let mut settings = fixture();
            settings.pages[0].controls[0].when = Some(serde_json::from_value(condition).unwrap());
            assert!(settings.validate().is_err());
        }
        for step in [0., -1., f64::NAN, f64::INFINITY, 1e-12, 0.3] {
            let mut settings = fixture();
            settings.pages[0].controls[1].step = Some(step);
            assert!(settings.validate().is_err());
        }
        let mut settings = fixture();
        settings.pages[1].controls[0].choices = Some(vec!["warm".into(), "warm".into()]);
        assert!(settings.validate().is_err());
        let mut settings = fixture();
        settings.pages[0].controls[0].min = Some(0.);
        assert!(settings.validate().is_err());
    }

    #[test]
    fn rejects_ambiguous_or_excessive_settings() {
        assert!(serde_json::from_str::<Settings>("[[],[]]").is_err());
        assert!(serde_json::from_str::<Condition>(r#"["grading",true]"#).is_err());
        assert!(serde_json::from_str::<Kind>(r#"{"toggle":null}"#).is_err());
        let pages = vec![json!({"id":"page","label":"Page","controls":[]}); 17];
        assert!(serde_json::from_value::<Settings>(json!({"pages":pages,"presets":[]})).is_err());
        assert!(
            serde_json::from_str::<Preset>(
                r#"{"id":"low","label":"Low","values":{"gain":0.1,"gain":0.2}}"#
            )
            .is_err()
        );
        for extra in [r#""when":null"#, r#""script":"run""#, r#""kind":"slider""#] {
            let src =
                format!(r#"{{"id":"aa","label":"AA","kind":"toggle","default":true,{extra}}}"#);
            assert!(serde_json::from_str::<Control>(&src).is_err());
        }
        let mut s = fixture();
        s.pages[1].controls[0].id = "gain".into();
        assert!(s.validate().is_err());
        let mut s = fixture();
        s.presets[1].id = "balanced".into();
        assert!(s.validate().is_err());
        let mut s = fixture();
        s.pages = vec![s.pages[0].clone(); 17];
        assert!(s.validate().is_err());
        let mut s = fixture();
        s.pages[0].label = "\u{202e}abc".into();
        assert!(s.validate().is_err());
    }
}
