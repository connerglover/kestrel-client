//! Explicit opt-in preview of personal controls only. Values are never interpreted as commands.
use crate::{Error, Result, disk};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

/// Numeric legacy key codes are inert preferences pending trusted input translation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalOptions {
    pub fov_degrees: Option<f32>,
    pub sensitivity: Option<f32>,
    pub invert_y: Option<bool>,
    pub gui_scale: Option<u8>,
    #[serde(default, deserialize_with = "read_bindings")]
    pub keys: BTreeMap<String, i16>,
}

// A plain map silently keeps the last value when the same action appears
// twice. Reject ambiguous previews and bound allocations to known actions.
fn read_bindings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, i16>, D::Error> {
    use serde::de::{Error, MapAccess, Visitor};

    struct Bindings;
    impl<'de> Visitor<'de> for Bindings {
        type Value = BTreeMap<String, i16>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique action bindings")
        }
        fn visit_map<A: MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut bindings = BTreeMap::new();
            while let Some((key, code)) = map.next_entry::<String, i16>()? {
                if !allowed_key(&key) || bindings.insert(key, code).is_some() {
                    return Err(A::Error::custom("Unknown or duplicate action."));
                }
            }
            Ok(bindings)
        }
    }
    deserializer.deserialize_map(Bindings)
}

fn allowed_key(name: &str) -> bool {
    matches!(
        name,
        "forward"
            | "back"
            | "left"
            | "right"
            | "jump"
            | "sprint"
            | "sneak"
            | "inventory"
            | "chat"
            | "attack"
            | "use"
            | "drop"
            | "pickItem"
            | "playerlist"
            | "command"
            | "togglePerspective"
            | "smoothCamera"
            | "fullscreen"
            | "screenshot"
            | "hotbar.1"
            | "hotbar.2"
            | "hotbar.3"
            | "hotbar.4"
            | "hotbar.5"
            | "hotbar.6"
            | "hotbar.7"
            | "hotbar.8"
            | "hotbar.9"
    )
}
impl PersonalOptions {
    pub(super) fn validate(&self) -> Result<()> {
        if self
            .fov_degrees
            .is_some_and(|f| !(30.0..=110.0).contains(&f))
            || self.sensitivity.is_some_and(|s| !(0.0..=1.0).contains(&s))
            || self.gui_scale.is_some_and(|s| s > 3)
            || self
                .keys
                .iter()
                .any(|(k, v)| !allowed_key(k) || !(-100..=255).contains(v))
        {
            return Err(Error::Invalid("Unsupported personal setting or value."));
        }
        Ok(())
    }
    pub(super) fn merge(&mut self, other: &Self) {
        self.fov_degrees = other.fov_degrees.or(self.fov_degrees);
        self.sensitivity = other.sensitivity.or(self.sensitivity);
        self.invert_y = other.invert_y.or(self.invert_y);
        self.gui_scale = other.gui_scale.or(self.gui_scale);
        self.keys.extend(other.keys.clone());
    }
}

#[derive(Debug)]
pub struct OptionsPreview {
    pub options: PersonalOptions,
    /// No unknown keys, values, source path or account data survive parsing.
    pub skipped: usize,
}
/// Parse only an explicitly selected 1.8.9 options.txt. The caller presents the
/// preview and may remove any fields before applying with Store::apply_options.
pub fn preview_options(path: impl AsRef<Path>) -> Result<OptionsPreview> {
    let path = disk::local_path(path.as_ref())?;
    if path.file_name().is_none_or(|name| name != "options.txt") {
        return Err(Error::Invalid("Select a local options.txt file."));
    }
    let bytes = disk::read(&path, 256 * 1024)?;
    let txt = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid("Expected UTF-8 options."))?;
    let mut options = PersonalOptions::default();
    let mut skipped = 0;
    let mut seen = HashSet::new();
    let malformed = || Error::Invalid("Malformed personal setting.");
    for raw in txt.trim_start_matches('\u{feff}').lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let Some((k, v)) = raw.split_once(':') else {
            skipped += 1;
            continue;
        };
        let v = v.trim();
        match k {
            // Legacy options.txt stores a normalized field of view. A newer
            // degrees-valued file must not be accidentally transformed a second time.
            "fov" => {
                let x = v.parse::<f32>().map_err(|_| malformed())?;
                if !(-1.0..=1.0).contains(&x) {
                    return Err(malformed());
                }
                options.fov_degrees = Some(70.0 + 40.0 * x);
            }
            "mouseSensitivity" => options.sensitivity = Some(v.parse().map_err(|_| malformed())?),
            "invertYMouse" => options.invert_y = Some(v.parse().map_err(|_| malformed())?),
            "guiScale" => options.gui_scale = Some(v.parse().map_err(|_| malformed())?),
            _ => {
                if let Some(key) = k.strip_prefix("key_key.").filter(|key| allowed_key(key)) {
                    options
                        .keys
                        .insert(key.into(), v.parse().map_err(|_| malformed())?);
                } else {
                    skipped += 1;
                    continue;
                }
            }
        }
        if !seen.insert(k) {
            return Err(Error::Invalid("Duplicate personal setting."));
        }
    }
    options.validate()?;
    Ok(OptionsPreview { options, skipped })
}
