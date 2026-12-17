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

/// World-space lighting applied while drawing geometry, before color passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World {
    /// Direction towards the light. Normalized when installing the plan.
    pub sun: [f32; 3],
    pub ambient: f32,
    pub strength: f32,
    pub fog: Option<Fog>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            sun: [-0.4, 0.85, 0.35],
            ambient: 0.30,
            strength: 0.70,
            fog: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    /// Start distance and transition length in scene units.
    pub start: f32,
    pub span: f32,
    /// Linear RGB, independent of the target's transfer function.
    pub color: [f32; 3],
}

/// Validated, immutable input for a single target size. Changing an option
/// creates a new plan without touching the active renderer.
#[derive(Debug)]
pub struct Prepared {
    size: [u32; 2],
    world: World,
    plan: Plan,
    grade: [f32; 4],
    vignette: f32,
}

impl Prepared {
    pub fn size(&self) -> [u32; 2] {
        self.size
    }
    pub fn world(&self) -> World {
        self.world
    }
    pub fn bytes(&self) -> u64 {
        self.plan.bytes
    }
    pub fn samples(&self) -> u64 {
        self.plan.samples
    }
    pub fn passes(&self) -> usize {
        self.plan.effects.len()
    }
    pub fn effects(&self) -> &[graph::Effect] {
        &self.plan.effects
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
        for id in ["sunlight", "fog"] {
            if let Some(c) = doc.settings.control(id)
                && c.kind != settings::Kind::Toggle
            {
                return Err(format!("{id} must be a toggle"));
            }
        }
        // Every value the settings page can offer must be safe to bind.
        for (id, lo, hi) in [
            ("exposure", -2., 2.),
            ("saturation", 0., 2.),
            ("warmth", -1., 1.),
            ("sharpness", 0., 1.),
            ("vignette", 0., 0.8),
            ("sun_azimuth", -180., 180.),
            ("sun_elevation", 0., 90.),
            ("ambient", 0., 1.),
            ("sun_strength", 0., 2.),
            ("fog_start", 0., 8192.),
            ("fog_span", 1., 8192.),
            ("fog_red", 0., 1.),
            ("fog_green", 0., 1.),
            ("fog_blue", 0., 1.),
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
        let mut world = World::default();
        if gates.get("sunlight") == Some(&Value::Bool(true)) {
            let (sin_a, cos_a) = scalar("sun_azimuth", -49., -180., 180.)?
                .to_radians()
                .sin_cos();
            let (sin_e, cos_e) = scalar("sun_elevation", 39., 0., 90.)?
                .to_radians()
                .sin_cos();
            world.sun = [sin_a * cos_e, sin_e, cos_a * cos_e];
            world.ambient = scalar("ambient", 0.24, 0., 1.)?;
            world.strength = scalar("sun_strength", 0.94, 0., 2.)?;
        }
        if gates.get("fog") == Some(&Value::Bool(true)) {
            world.fog = Some(Fog {
                start: scalar("fog_start", 138., 0., 8192.)?,
                span: scalar("fog_span", 496., 1., 8192.)?,
                color: [
                    scalar("fog_red", 0.16, 0., 1.)?,
                    scalar("fog_green", 0.27, 0., 1.)?,
                    scalar("fog_blue", 0.47, 0., 1.)?,
                ],
            });
        }
        Ok(Prepared {
            size,
            world,
            plan,
            grade,
            vignette,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn world_is_opt_in_and_independent_of_post_processing() {
        let pack = Pack::builtin().unwrap();
        let size = [1280, 720];
        let prepare =
            |name, values: &BTreeMap<_, _>| pack.prepare(name, values, size, MAX_SCRATCH).unwrap();
        let empty = BTreeMap::new();
        for id in ["potato", "competitive", "balanced"] {
            assert_eq!(prepare(id, &empty).world(), World::default());
        }
        let cinematic = prepare("cinematic", &empty);
        assert_eq!(cinematic.size(), size);
        let lit = cinematic.world();
        assert!(lit.sun[0] < 0. && lit.sun[1] > 0. && lit.sun[2] > 0.);
        assert_eq!((lit.ambient, lit.strength), (0.24, 0.94));
        assert_eq!(
            lit.fog,
            Some(Fog {
                start: 138.,
                span: 496.,
                color: [0.16, 0.27, 0.47],
            })
        );
        let on = |v| {
            BTreeMap::from([
                ("sunlight".into(), Value::Bool(v)),
                ("fog".into(), Value::Bool(v)),
            ])
        };
        assert_eq!(prepare("cinematic", &on(false)).world(), World::default());
        let world_only = pack.prepare("potato", &on(true), size, 0).unwrap();
        assert_eq!(world_only.world(), lit);
        assert_eq!(
            (
                world_only.passes(),
                world_only.bytes(),
                world_only.samples()
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn world_overrides_cover_cardinal_directions_and_minimum_span() {
        let pack = Pack::builtin().unwrap();
        let mut values = BTreeMap::from([
            ("sunlight".into(), json!(true)),
            ("sun_elevation".into(), json!(0)),
            ("ambient".into(), json!(0)),
            ("sun_strength".into(), json!(2)),
            ("fog".into(), json!(true)),
            ("fog_start".into(), json!(0)),
            ("fog_span".into(), json!(1)),
            ("fog_red".into(), json!(0)),
            ("fog_green".into(), json!(1)),
            ("fog_blue".into(), json!(0.5)),
        ]);
        for (azimuth, direction) in [
            (0, [0., 0., 1.]),
            (90, [1., 0., 0.]),
            (-90, [-1., 0., 0.]),
            (180, [0., 0., -1.]),
        ] {
            values.insert("sun_azimuth".into(), json!(azimuth));
            let world = pack.prepare("potato", &values, [1, 1], 0).unwrap().world();
            for (component, target) in world.sun.into_iter().zip(direction) {
                assert!((component - target).abs() < 1e-6);
            }
            assert_eq!((world.ambient, world.strength), (0., 2.));
            assert_eq!(
                world.fog,
                Some(Fog {
                    start: 0.,
                    span: 1.,
                    color: [0., 1., 0.5],
                })
            );
        }
    }

    #[test]
    fn inactive_world_parameters_still_require_safe_ranges_and_types() {
        let mut doc: Value = serde_json::from_slice(DAYLIGHT).unwrap();
        doc["settings"]["presets"]
            .as_array_mut()
            .unwrap()
            .truncate(1);
        let parse = |doc: &Value| Pack::parse(&serde_json::to_vec(doc).unwrap());
        // No activation even if the internal flags are true under a disabled parent.
        for c in doc["settings"]["pages"][2]["controls"]
            .as_array_mut()
            .unwrap()
        {
            if c["kind"] == "toggle" {
                c["default"] = json!(true);
                c["when"] = json!({"id":"grading","equals":true});
            }
        }
        let pack = parse(&doc).unwrap();
        assert_eq!(
            pack.prepare("potato", &BTreeMap::new(), [1, 1], 0)
                .unwrap()
                .world(),
            World::default()
        );
        for (id, value) in [
            ("fog_span", json!(0)),
            ("sun_elevation", json!(91)),
            ("fog", json!(0)),
        ] {
            assert!(
                pack.prepare("potato", &BTreeMap::from([(id.into(), value)]), [1, 1], 0)
                    .is_err()
            );
        }
        for (id, field, value) in [
            ("fog_span", "min", 0),
            ("sun_elevation", "max", 91),
            ("fog_blue", "max", 2),
        ] {
            let mut invalid = doc.clone();
            let controls = invalid["settings"]["pages"][2]["controls"]
                .as_array_mut()
                .unwrap();
            controls.iter_mut().find(|c| c["id"] == id).unwrap()[field] = json!(value);
            assert_eq!(
                parse(&invalid).err(),
                Some(format!("Unsupported range for {id}"))
            );
        }
        // A numeric control cannot take the place of a world toggle, even
        // when a valid settings graph does not reference that toggle.
        doc["settings"]["pages"][2]["controls"] = json!([{
            "id":"fog", "label":"Mist", "kind":"slider", "min":0, "max":1, "step":1, "default":0
        }]);
        assert_eq!(parse(&doc).err(), Some("fog must be a toggle".into()));
        // Schema 1 packs can omit the entire page.
        doc["settings"]["pages"].as_array_mut().unwrap().pop();
        assert_eq!(
            parse(&doc)
                .unwrap()
                .prepare("potato", &BTreeMap::new(), [1, 1], 0)
                .unwrap()
                .world(),
            World::default()
        );
    }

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
