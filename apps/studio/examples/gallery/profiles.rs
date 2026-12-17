//! Explicit, local profile commands for the shader preview tool.
use super::{
    MAX_PACK_BYTES, Preview, Result, SCRATCH_BUDGET, SIZE, Shot, USAGE, cost, overview, pack_path,
    render,
};
use kestrel_runtime::{package::sha256_hex, safety::Session};
use kestrel_scene::shader::DAYLIGHT;
use kestrel_store::{References, ShaderSettings, Store, read_selected_file};
use kestrel_studio::profile_shader::resolve;
use serde_json::Value;
use std::{collections::BTreeMap, ffi::OsString, path::Path};

fn open(data: &OsString, id: &OsString) -> Result<(Store, u64)> {
    let text = id.to_str().ok_or(USAGE)?;
    let id = text.parse::<u64>().map_err(|_| USAGE)?;
    if id == 0 || id.to_string() != text {
        return Err(USAGE.into());
    }
    Ok((Store::open_existing(Path::new(data))?, id))
}

fn read(file: &OsString) -> Result<Vec<u8>> {
    Ok(read_selected_file(pack_path(file)?, MAX_PACK_BYTES)?)
}

pub(super) fn shot(data: &OsString, id: &OsString, files: &[OsString]) -> Result<Shot> {
    let (store, id) = open(data, id)?;
    let profile = store.resolved(id)?;
    let local = match files {
        [] => None,
        [file] => Some(read(file)?),
        _ => return Err(USAGE.into()),
    };
    let shader = resolve(&profile.references, local.as_deref(), SIZE, SCRATCH_BUDGET)?;
    Ok(Shot {
        id: "preview",
        camera: overview(),
        shader,
    })
}

fn show(references: &References) {
    if let Some(name) = &references.shader {
        println!("Shader {name}");
        if let Some(settings) = &references.shader_settings {
            println!("Preset {}\nSHA-256 {}", settings.preset, settings.sha256);
            for (k, v) in &settings.overrides {
                println!("{k}={v}");
            }
        } else {
            println!("Unresolved reference. Select a pack and preset before rendering.");
        }
    } else {
        println!("No shader selected");
    }
}

fn overrides(items: &[OsString]) -> Result<BTreeMap<String, Value>> {
    if items.len() > 128 {
        return Err("At most 128 settings are allowed.".into());
    }
    let mut values = BTreeMap::new();
    for item in items {
        let (key, raw) = item.to_str().and_then(|s| s.split_once('=')).ok_or(USAGE)?;
        let value: Value = serde_json::from_str(raw).map_err(|_| USAGE)?;
        if !(value.is_number() || value.is_boolean()) {
            return Err("Use true, false, a number or a zero-based choice index.".into());
        }
        if values.insert(key.to_owned(), value).is_some() {
            return Err("Supply each setting only once.".into());
        }
    }
    Ok(values)
}

pub(super) fn command(args: &[OsString]) -> Result<()> {
    let [op, data, id, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let (mut store, id) = open(data, id)?;
    let exe = std::env::current_exe()?;
    let session = Session::at(exe.parent().ok_or("Missing installation directory")?);
    match (op.to_str(), rest) {
        (Some("--show-profile"), []) => (),
        (Some("--clear-profile"), []) => {
            session.require_active()?;
            store.save_changes(|draft| draft.set_shader(id, None))?;
        }
        (Some("--save-profile"), [source, preset, items @ ..]) => {
            session.require_active()?;
            let local = if source == "daylight" {
                None
            } else {
                Some(read(source)?)
            };
            let name = if local.is_some() { "local" } else { "daylight" };
            let settings = ShaderSettings {
                preset: preset.to_str().ok_or(USAGE)?.to_owned(),
                sha256: sha256_hex(local.as_deref().unwrap_or(DAYLIGHT)),
                overrides: overrides(items)?,
            };
            // Only this process's draft changes until the full frame and
            // source check succeed. Store::save also checks the file revision.
            store.set_shader(id, Some((name, settings)))?;
            let references = store.resolved(id)?.references;
            let prepared = resolve(&references, local.as_deref(), SIZE, SCRATCH_BUDGET)?
                .ok_or("Missing shader selection")?;
            let expected = cost(&prepared);
            let Preview {
                mut renderer,
                mut gpu,
                canvas,
            } = Preview::new()?;
            renderer.try_shader(prepared, |candidate| -> Result<()> {
                render(&mut gpu, candidate, &canvas, overview(), Some(expected))?;
                if let Some(original) = local
                    && read(source)? != original
                {
                    return Err("The pack changed during validation. Review it again.".into());
                }
                session.require_active()?;
                store.save()?;
                Ok(())
            })?;
            println!(
                "Checked a {}x{} frame and saved profile {id}.",
                SIZE[0], SIZE[1]
            );
        }
        _ => return Err(USAGE.into()),
    }
    show(&store.resolved(id)?.references);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arguments_reject_duplicate_settings_and_free_text() {
        for s in ["x", "x=NaN", "x=\"path\"", "x=[]", "x=null", "x={}"] {
            assert!(overrides(&[s.into()]).is_err());
        }
        assert!(overrides(&["x=0".into(), "x=1".into()]).is_err());
        assert_eq!(
            overrides(&["x=true".into(), "gain=0.8".into()]).unwrap()["gain"],
            0.8
        );
    }
}
