//! Resolve an inert profile choice against host-supplied bytes. Never open a
//! path, search for a dependency or install a file mentioned by a profile.
use kestrel_runtime::package::sha256_hex;
use kestrel_scene::shader::{DAYLIGHT, MAX_PACK_BYTES, Pack, Prepared, settings::Kind};
use kestrel_store::References;

/// Call on profile activation or a viewport change, outside the frame loop.
/// `None` means the profile explicitly has no shader. A missing dependency
/// is an error, so callers can retain an existing good plan in the same profile.
pub fn resolve(
    references: &References,
    local: Option<&[u8]>,
    size: [u32; 2],
    budget: u64,
) -> Result<Option<Prepared>, String> {
    let bytes = match (references.shader.as_deref(), local) {
        (None, None) if references.shader_settings.is_none() => return Ok(None),
        (Some("daylight"), None) => DAYLIGHT,
        (Some("local"), Some(bytes)) => bytes,
        (Some("local"), None) => {
            return Err("Select the original local shader JSON for this profile.".into());
        }
        (_, Some(_)) => return Err("This profile does not use a local shader file.".into()),
        _ => {
            return Err(
                "Unresolved shader reference. Save a verified selection or clear it.".into(),
            );
        }
    };
    let selection = references
        .shader_settings
        .as_ref()
        .ok_or("No pinned shader settings. Save a verified selection or clear it.")?;
    if bytes.len() > MAX_PACK_BYTES || sha256_hex(bytes) != selection.sha256 {
        return Err(
            "Shader pack changed. Select the original or review and save the new version.".into(),
        );
    }
    let pack = Pack::parse(bytes)?;
    // A choice index is meaningful only after the complete pack has matched.
    let mut values = selection.overrides.clone();
    for (key, value) in &mut values {
        let control = pack
            .settings()
            .control(key)
            .ok_or("Unknown shader control")?;
        if control.kind == Kind::Choice {
            let choice = value
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| control.choices.as_ref()?.get(i))
                .ok_or_else(|| format!("Invalid zero-based choice for {key}"))?;
            *value = choice.clone().into();
        }
    }
    pack.prepare(&selection.preset, &values, size, budget)
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_store::ShaderSettings;
    use serde_json::{Value, json};

    fn selection(bytes: &[u8]) -> References {
        References {
            shader: Some("local".into()),
            shader_settings: Some(ShaderSettings {
                sha256: sha256_hex(bytes),
                preset: "balanced".into(),
                overrides: Default::default(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn fingerprint_and_source_are_both_required() {
        let mut r = selection(DAYLIGHT);
        let prepare = |r: &References, local: Option<&[u8]>| resolve(r, local, [32, 32], 4096);
        assert!(prepare(&r, None).is_err());
        let mut edited = DAYLIGHT.to_vec();
        edited.push(b' ');
        assert!(Pack::parse(&edited).is_ok());
        assert!(prepare(&r, Some(&edited)).is_err());
        assert_eq!(prepare(&r, Some(DAYLIGHT)).unwrap().unwrap().passes(), 1);
        r.shader = Some("daylight".into());
        assert!(prepare(&r, Some(DAYLIGHT)).is_err());
        assert!(resolve(&r, None, [32, 32], 4095).is_err());
        assert!(prepare(&r, None).unwrap().is_some());
        r.shader_settings = None;
        assert!(prepare(&r, None).is_err());
        r.shader = None;
        assert!(prepare(&r, None).unwrap().is_none());
    }

    #[test]
    fn pinned_choices_resolve_before_conditional_passes() {
        let mut pack: Value = serde_json::from_slice(DAYLIGHT).unwrap();
        let controls = pack["settings"]["pages"][0]["controls"]
            .as_array_mut()
            .unwrap();
        controls[0]["when"] = json!({"id":"tone","equals":"Warm"});
        controls.push(json!({"id":"tone","label":"Tone","kind":"choice","choices":["Flat","Warm"],"default":"Flat"}));
        let bytes = serde_json::to_vec(&pack).unwrap();
        let mut r = selection(&bytes);
        for (value, expected) in [
            (json!(0), Some(0)),
            (json!(1), Some(1)),
            (json!(2), None),
            (json!(0.5), None),
            (json!(true), None),
        ] {
            r.shader_settings
                .as_mut()
                .unwrap()
                .overrides
                .insert("tone".into(), value);
            let actual = resolve(&r, Some(&bytes), [32, 32], 4096)
                .ok()
                .flatten()
                .map(|p| p.passes());
            assert_eq!(actual, expected);
        }
    }
}
