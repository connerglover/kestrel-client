//! Single-input color passes run between scene rendering and HUD composition.
//! An inactive pass forwards its input. The chain still names every declared pass.
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, SeqAccess, Visitor},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

const MAX_PASSES: usize = 8;
const MAX_DIMENSION: u32 = 8192;
const MAX_SAMPLES: u64 = 200_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Grade,
    Vignette,
    Sharpen,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub effects: Vec<Effect>,
    /// Peak intermediate RGBA8 storage, excluding the host's destination.
    pub bytes: u64,
    /// Texture reads across all enabled full-resolution passes.
    pub samples: u64,
}

// Reject positional arrays, explicit null gates, unknown fields and duplicates.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Pass {
    Color {
        id: String,
        input: String,
        effect: String,
        #[serde(default, deserialize_with = "gate")]
        when: Option<String>,
    },
}

fn gate<'de, D: Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    String::deserialize(de).map(Some)
}

#[derive(Clone, Debug)]
pub struct Graph(Vec<Pass>);

impl<'de> Deserialize<'de> for Graph {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Chain;
        impl<'de> Visitor<'de> for Chain {
            type Value = Graph;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an ordered list of scene color passes")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Graph, A::Error> {
                let mut passes = Vec::new();
                while let Some(pass) = seq.next_element()? {
                    if passes.len() == MAX_PASSES {
                        return Err(A::Error::custom("at most eight scene passes are allowed"));
                    }
                    passes.push(pass);
                }
                Ok(Graph(passes))
            }
        }
        de.deserialize_seq(Chain)
    }
}

impl Graph {
    fn enabled(&self, values: &BTreeMap<String, Value>) -> Result<Vec<Effect>, String> {
        let mut previous = "scene";
        let mut names = BTreeSet::from([previous]);
        let mut effects = Vec::new();
        for (i, pass) in self.0.iter().enumerate() {
            let Pass::Color {
                id,
                input,
                effect,
                when,
            } = pass;
            if !(1..=64).contains(&id.len())
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                || !names.insert(id)
            {
                return Err(format!("Invalid or duplicate pass id at index {i}"));
            }
            if input != previous {
                return Err(format!("Pass {id} must read {previous}"));
            }
            previous = id;
            let effect = match effect.as_str() {
                "grade" => Effect::Grade,
                "vignette" => Effect::Vignette,
                "sharpen" => Effect::Sharpen,
                _ => return Err(format!("Unknown effect on pass {id}")),
            };
            let active = match when {
                None => true,
                Some(key) => values
                    .get(key)
                    .and_then(Value::as_bool)
                    .ok_or_else(|| format!("Pass {id} needs a boolean setting for when"))?,
            };
            if active {
                effects.push(effect);
            }
        }
        Ok(effects)
    }

    pub fn validate(&self, values: &BTreeMap<String, Value>) -> Result<(), String> {
        self.enabled(values).map(|_| ())
    }

    pub fn plan(
        &self,
        values: &BTreeMap<String, Value>,
        size: [u32; 2],
        budget: u64,
    ) -> Result<Plan, String> {
        if !size.iter().all(|n| (1..=MAX_DIMENSION).contains(n)) {
            return Err("Scene dimensions must be between 1 and 8192".into());
        }
        let effects = self.enabled(values)?;
        // At most 8192² pixels and eight five-tap passes fit comfortably in u64.
        let pixels = u64::from(size[0]) * u64::from(size[1]);
        let bytes = pixels * 4 * effects.len().min(2) as u64;
        if bytes > budget {
            return Err(format!(
                "Scene passes require {bytes} bytes, budget is {budget}"
            ));
        }
        let reads: u64 = effects
            .iter()
            .map(|effect| match effect {
                Effect::Grade | Effect::Vignette => 1,
                Effect::Sharpen => 5,
            })
            .sum();
        let samples = pixels * reads;
        if samples > MAX_SAMPLES {
            return Err(format!(
                "Scene passes require {samples} reads, limit is {MAX_SAMPLES}"
            ));
        }
        Ok(Plan {
            effects,
            bytes,
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn disabled_passes_forward_color_without_using_textures() {
        let graph: Graph = serde_json::from_value(json!([
            {"id":"first","input":"scene","effect":"grade","when":"a"},
            {"id":"second","input":"first","effect":"sharpen","when":"b"},
            {"id":"last","input":"second","effect":"vignette","when":"c"}
        ]))
        .unwrap();
        let mut values = BTreeMap::from(["a", "b", "c"].map(|id| (id.into(), json!(false))));
        let size = [10, 4];
        let empty = graph.plan(&values, size, 0).unwrap();
        assert_eq!(
            empty,
            Plan {
                effects: vec![],
                bytes: 0,
                samples: 0
            }
        );
        values.insert("c".into(), json!(true));
        assert!(graph.plan(&values, size, 159).is_err());
        let last = graph.plan(&values, size, 160).unwrap();
        assert_eq!(
            last,
            Plan {
                effects: vec![Effect::Vignette],
                bytes: 160,
                samples: 40
            }
        );
        values.insert("a".into(), json!(true));
        assert!(graph.plan(&values, size, 319).is_err());
        let two = graph.plan(&values, size, 320).unwrap();
        assert_eq!(two.effects, [Effect::Grade, Effect::Vignette]);
        values.insert("b".into(), json!(true));
        let three = graph.plan(&values, size, 320).unwrap();
        assert_eq!(
            three.effects,
            [Effect::Grade, Effect::Sharpen, Effect::Vignette]
        );
        assert_eq!((three.bytes, three.samples), (320, 280));
    }

    #[test]
    fn dimensions_and_sample_limits_apply_before_submission() {
        let graph: Graph = serde_json::from_value(json!([
            {"id":"sharp","input":"scene","effect":"sharpen"}
        ]))
        .unwrap();
        let plan = |size| graph.plan(&BTreeMap::new(), size, u64::MAX);
        for size in [[0, 1], [1, 8193], [u32::MAX; 2], [8000, 5001]] {
            assert!(plan(size).is_err());
        }
        assert_eq!(plan([8192, 1]).unwrap().bytes, 32768);
        assert_eq!(plan([8000, 5000]).unwrap().samples, MAX_SAMPLES);
    }

    #[test]
    fn invalid_chains_fail_even_when_gated_off() {
        let values = BTreeMap::from([("off".into(), json!(false)), ("number".into(), json!(0))]);
        for (id, input, effect, when) in [
            ("a", "a", "grade", "off"),
            ("scene", "a", "grade", "off"),
            ("b", "scene", "grade", "off"),
            ("b", "b", "grade", "off"),
            ("b", "a", "custom", "off"),
            ("b", "a", "grade", "missing"),
            ("b", "a", "grade", "number"),
            ("bad id", "a", "grade", "off"),
        ] {
            let graph: Graph = serde_json::from_value(json!([
                {"id":"a","input":"scene","effect":"grade"},
                {"id":id,"input":input,"effect":effect,"when":when}
            ]))
            .unwrap();
            assert!(graph.validate(&values).is_err());
        }
    }

    #[test]
    fn rejects_non_object_passes_unknown_fields_and_excess_work() {
        for input in [
            r#"[["a","scene","grade"]]"#,
            r#"[{"id":"a","input":"scene","effect":"grade","when":null}]"#,
            r#"[{"id":"a","input":"scene","effect":"grade","code":"x"}]"#,
            r#"[{"id":"a","id":"b","input":"scene","effect":"grade"}]"#,
        ] {
            assert!(serde_json::from_str::<Graph>(input).is_err(), "{input}");
        }
        let pass = json!({"id":"a","input":"scene","effect":"grade"});
        assert!(serde_json::from_value::<Graph>(Value::Array(vec![pass; 9])).is_err());
    }
}
