//! Data-only shader preferences. The renderer must match the selected pack's
//! digest, then validate the preset, choice indices and values against its schema.
use crate::{Error, Result, Store};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const MAX_OVERRIDES: usize = 128;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShaderSettings {
    pub sha256: String,
    pub preset: String,
    /// Only toggles and numbers. A choice is an index in the pinned pack,
    /// so sharing never copies arbitrary user or pack-provided text.
    pub overrides: BTreeMap<String, Value>,
}

// Match the scene control ID grammar without making profile storage depend on wgpu.
fn valid_id(id: &str) -> bool {
    id.len() <= 48
        && id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
}

impl ShaderSettings {
    pub(super) fn validate(&self) -> Result<()> {
        if self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || !valid_id(&self.preset)
        {
            return Err(Error::Invalid("Invalid shader digest or preset."));
        }
        if self.overrides.len() > MAX_OVERRIDES {
            return Err(Error::TooLarge);
        }
        for (id, value) in &self.overrides {
            if !valid_id(id)
                || !(value.is_boolean() || value.as_f64().is_some_and(|v| v.abs() <= 1e9))
            {
                return Err(Error::Invalid("Invalid shader override."));
            }
        }
        Ok(())
    }
}

// A plain map would silently accept the last of several conflicting values.
fn read_overrides<'de, D: Deserializer<'de>>(
    de: D,
) -> std::result::Result<BTreeMap<String, Value>, D::Error> {
    use serde::de::{Error as _, MapAccess, Visitor};

    struct Overrides;
    impl<'de> Visitor<'de> for Overrides {
        type Value = BTreeMap<String, Value>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique shader overrides")
        }
        fn visit_map<A: MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut values = BTreeMap::new();
            while let Some((id, value)) = map.next_entry()? {
                if values.len() == MAX_OVERRIDES || values.insert(id, value).is_some() {
                    return Err(A::Error::custom("Too many or duplicate shader overrides."));
                }
            }
            Ok(values)
        }
    }
    de.deserialize_map(Overrides)
}

impl<'de> Deserialize<'de> for ShaderSettings {
    fn deserialize<D: Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
        // Require named fields even inside a shared profile.
        #[derive(Deserialize)]
        #[serde(untagged, deny_unknown_fields)]
        enum Selection {
            Fields {
                sha256: String,
                preset: String,
                #[serde(deserialize_with = "read_overrides")]
                overrides: BTreeMap<String, Value>,
            },
        }
        let Selection::Fields {
            sha256,
            preset,
            overrides,
        } = Selection::deserialize(de)?;
        let settings = Self {
            sha256,
            preset,
            overrides,
        };
        settings.validate().map_err(serde::de::Error::custom)?;
        Ok(settings)
    }
}

impl<Root> Store<Root> {
    /// Stage only the shader choice. Changing inherited references would
    /// silently detach the plugin and resource lists as well.
    pub fn set_shader(&mut self, id: u64, selection: Option<(&str, ShaderSettings)>) -> Result<()> {
        let profile = self.data.profile(id)?;
        if profile.sources.references.is_some() {
            return Err(Error::Invalid(
                "Shader references are inherited. Duplicate this profile to edit them independently.",
            ));
        }
        let mut references = profile.references.clone();
        (references.shader, references.shader_settings) = selection
            .map(|(id, settings)| (id.to_owned(), settings))
            .unzip();
        self.set_references(id, references)
    }
}
