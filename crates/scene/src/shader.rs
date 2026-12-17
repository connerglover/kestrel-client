//! Local shader data. Only trusted built-in GPU functions can run in schema 1.
pub mod graph;
mod post;
pub mod settings;
pub(crate) use post::Post;

use graph::{Graph, Plan};
use serde::Deserialize;
use serde_json::Value;
use settings::Settings;
use std::collections::BTreeMap;

pub const MAX_PACK_BYTES: usize = 128 * 1024;
pub const MAX_SCRATCH: u64 = 128 << 20;
pub const DAYLIGHT: &[u8] = include_bytes!("shader/daylight.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    settings: Settings,
    passes: Graph,
}

pub struct Pack(Document);

/// Validated, immutable input for a single target size. Changing an option
/// creates a new plan without touching the active renderer.
#[derive(Debug)]
pub struct Prepared {
    size: [u32; 2],
    plan: Plan,
    grade: [f32; 4],
    vignette: f32,
}

impl Prepared {
    pub fn bytes(&self) -> u64 {
        self.plan.bytes
    }
    pub fn samples(&self) -> u64 {
        self.plan.samples
    }
    pub fn passes(&self) -> usize {
        self.plan.effects.len()
    }
}

impl Pack {
    pub fn builtin() -> Result<Self, String> {
        Self::parse(DAYLIGHT)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_PACK_BYTES {
            return Err("Shader pack exceeds 128 KiB".into());
        }
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err("Expected a shader object".into());
        }
        let doc: Document = serde_json::from_slice(bytes).map_err(|e| {
            format!(
                "Invalid shader document at line {}, column {}",
                e.line(),
                e.column()
            )
        })?;
        if doc.schema != 1 {
            return Err("Unsupported shader schema".into());
        }
        doc.settings.validate()?;
        // Every value the settings page can offer must be safe to bind.
        for (id, lo, hi) in [
            ("exposure", -2., 2.),
            ("saturation", 0., 2.),
            ("warmth", -1., 1.),
            ("sharpness", 0., 1.),
            ("vignette", 0., 0.8),
        ] {
            if let Some(c) = doc.settings.control(id)
                && !(c.min.is_some_and(|min| min >= lo) && c.max.is_some_and(|max| max <= hi))
            {
                return Err(format!("Unsupported range for {id}"));
            }
        }
        let pack = Self(doc);
        for preset in &pack.0.settings.presets {
            pack.prepare(&preset.id, &Default::default(), [1, 1], MAX_SCRATCH)?;
        }
        Ok(pack)
    }

    pub fn settings(&self) -> &Settings {
        &self.0.settings
    }

    pub fn prepare(
        &self,
        preset: &str,
        overrides: &BTreeMap<String, Value>,
        size: [u32; 2],
        budget: u64,
    ) -> Result<Prepared, String> {
        let settings = &self.0.settings;
        let values = settings.resolve(preset, overrides)?;
        let mut gates = values.clone();
        for (key, value) in &mut gates {
            if value.is_boolean() && !settings.enabled(key, &values) {
                *value = Value::Bool(false)
            }
        }
        let plan = self.0.passes.plan(&gates, size, budget.min(MAX_SCRATCH))?;
        // Bound actual GPU parameters independently of the author's UI range.
        let scalar = |id: &str, default: f32, lo: f64, hi: f64| -> Result<f32, String> {
            let Some(value) = values.get(id) else {
                return Ok(default);
            };
            let number = value
                .as_f64()
                .filter(|v| (lo..=hi).contains(v))
                .ok_or_else(|| format!("Invalid shader parameter {id}"))?;
            if !settings.enabled(id, &values) {
                return Ok(default);
            }
            Ok(number as f32)
        };
        let grade = [
            scalar("exposure", 0., -2., 2.)?.exp2(),
            scalar("saturation", 1., 0., 2.)?,
            scalar("warmth", 0., -1., 1.)?,
            scalar("sharpness", 0.2, 0., 1.)?,
        ];
        let vignette = scalar("vignette", 0.25, 0., 0.8)?;
        Ok(Prepared {
            size,
            plan,
            grade,
            vignette,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_pipelines_have_explicit_costs() {
        let p = Pack::builtin().unwrap();
        for (name, count, textures, reads) in [
            ("potato", 0, 0, 0),
            ("competitive", 2, 2, 6),
            ("balanced", 1, 1, 1),
            ("cinematic", 3, 2, 7),
        ] {
            let plan = p
                .prepare(name, &Default::default(), [1280, 720], MAX_SCRATCH)
                .unwrap();
            assert_eq!(
                (plan.passes(), plan.bytes(), plan.samples()),
                (count, textures * 1280 * 720 * 4, reads * 1280 * 720)
            );
        }
        let changes = BTreeMap::from([("grading".into(), Value::Bool(false))]);
        assert_eq!(
            p.prepare("balanced", &changes, [1280, 720], 0)
                .unwrap()
                .passes(),
            0
        );
        assert!(
            p.prepare("cinematic", &Default::default(), [1280, 720], 100)
                .is_err()
        );
    }

    #[test]
    fn disabled_nested_toggle_cannot_schedule_a_pass() {
        let mut doc: Value = serde_json::from_slice(DAYLIGHT).unwrap();
        doc["settings"]["pages"][1]["controls"][0]["when"] =
            serde_json::json!({"id":"grading","equals":true});
        let p = Pack::parse(&serde_json::to_vec(&doc).unwrap()).unwrap();
        let overrides = BTreeMap::from([("grading".into(), Value::Bool(false))]);
        assert_eq!(
            p.prepare("competitive", &overrides, [1280, 720], 0)
                .unwrap()
                .passes(),
            0
        );
        assert_eq!(
            p.prepare("competitive", &Default::default(), [1280, 720], MAX_SCRATCH)
                .unwrap()
                .passes(),
            2
        );
    }

    #[test]
    fn limits_apply_to_the_document_and_to_author_defined_ranges() {
        assert!(Pack::parse(&vec![b' '; MAX_PACK_BYTES + 1]).is_err());
        let mut doc: Value = serde_json::from_slice(DAYLIGHT).unwrap();
        let check = |d: &Value| Pack::parse(&serde_json::to_vec(d).unwrap()).is_err();
        doc["schema"] = 2.into();
        assert!(check(&doc));
        doc["schema"] = 1.into();
        doc["wgsl"] = "unknown".into();
        assert!(check(&doc));
        doc.as_object_mut().unwrap().remove("wgsl");
        doc["settings"]["pages"][0]["controls"][1]["max"] = 5.into();
        assert!(check(&doc));
        doc["settings"]["presets"][2]["values"]["exposure"] = 4.into();
        assert!(check(&doc));
    }
}
