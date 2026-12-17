//! Local, user-directed transfers. Never activate plugins or change the current profile.
use super::{hex, profile_id, require_extension};
use kestrel_runtime::theme::Theme;
use kestrel_store::{
    PersonalOptions, ProfileBackup, ProfileParts, SharedProfile, Store, preview_options,
    read_selected_file, write_new_file,
};
use kestrel_styles::Sheet;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, error::Error, ffi::OsString, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn categories(list: &str, migration: bool) -> Result<ProfileParts> {
    let mut parts = ProfileParts::default();
    for category in list.split(',') {
        let enabled = match category {
            "preferences" => &mut parts.preferences,
            "bindings" => &mut parts.bindings,
            _ if migration => return Err("Migrate accepts only preferences and bindings.".into()),
            "style" => &mut parts.style,
            "plugins" => &mut parts.plugins,
            "resources" => &mut parts.resources,
            "shader" => &mut parts.shader,
            _ => return Err("Unknown or empty profile category. See kestrel --help.".into()),
        };
        if std::mem::replace(enabled, true) {
            return Err("Choose each category only once.".into());
        }
    }
    Ok(parts)
}

// The current KSS grammar has no string literals. A comment is a token
// separator. Keep one space so removing private notes cannot join tokens.
fn public_style(source: &str) -> Result<String> {
    Sheet::parse(source)?;
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    while let Some((left, comment)) = rest.split_once("/*") {
        output.push_str(left);
        output.push(' ');
        rest = comment.split_once("*/").ok_or("Unclosed KSS comment.")?.1;
    }
    output.push_str(rest);
    Sheet::parse(&output)?;
    Ok(output)
}

fn describe<T: std::fmt::Display>(label: &str, before: Option<T>, after: Option<T>) {
    let display = |value: Option<T>| value.map_or_else(|| "unset".to_owned(), |v| v.to_string());
    println!("{label}  {} -> {}", display(before), display(after));
}

fn show_changes(before: &SharedProfile, after: &SharedProfile, parts: ProfileParts) {
    if parts.style {
        println!("Replace style and layout with this KSS (empty uses defaults)");
        for line in after.kss.lines() {
            println!("  {line:?}");
        }
    }
    let old = &before.options;
    let new = &after.options;
    if parts.preferences {
        describe("FOV in degrees", old.fov_degrees, new.fov_degrees);
        describe("Mouse sensitivity", old.sensitivity, new.sensitivity);
        describe("Invert Y", old.invert_y, new.invert_y);
        describe("GUI scale", old.gui_scale, new.gui_scale);
    }
    if parts.bindings {
        for (action, code) in &new.keys {
            describe(
                &format!("Binding {action}"),
                old.keys.get(action),
                Some(code),
            );
        }
    }
    let old = &before.references;
    let new = &after.references;
    if parts.plugins {
        println!("Plugin IDs {:?} -> {:?}", old.plugins, new.plugins);
    }
    if parts.resources {
        println!("Resource IDs {:?} -> {:?}", old.resources, new.resources);
    }
    if parts.shader {
        describe("Shader ID", old.shader.as_ref(), new.shader.as_ref());
        let old = old.shader_settings.as_ref();
        let new = new.shader_settings.as_ref();
        if old.is_some() || new.is_some() {
            describe(
                "Pack SHA-256",
                old.map(|s| &s.sha256),
                new.map(|s| &s.sha256),
            );
            describe(
                "Shader preset",
                old.map(|s| &s.preset),
                new.map(|s| &s.preset),
            );
            // This category replaces every override. Show removals as well as additions.
            let keys: BTreeSet<_> = old
                .into_iter()
                .chain(new)
                .flat_map(|s| s.overrides.keys())
                .collect();
            for key in keys {
                describe(
                    &format!("Shader override {key}"),
                    old.and_then(|s| s.overrides.get(key)),
                    new.and_then(|s| s.overrides.get(key)),
                );
            }
        }
        println!(
            "Shader references cannot fetch, install or authorize packs. Verify local content before use."
        );
    }
    println!("No installations or grants. The original and selection stay unchanged.");
}

// Length prefixes keep paths and command fields unambiguous even on non-UTF8 systems.
// This is a local stale-preview check, never proof of authorship or permission.
fn confirmation(fields: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"kestrel/profile-transfer/v1");
    for field in fields {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field);
    }
    hex(hash.finalize().into())
}

fn receipt(store: &Store, root: &Path, id: u64) -> Result<String> {
    Ok(confirmation(&[
        b"undo-copy",
        std::path::absolute(root)?.as_os_str().as_encoded_bytes(),
        &store.revision().to_le_bytes(),
        &serde_json::to_vec(&store.resolved(id)?)?,
    ]))
}

fn validate_style(kss: &str) -> kestrel_store::Result<()> {
    Sheet::parse(kss)
        .map(|_| ())
        .map_err(|_| kestrel_store::Error::Invalid("A profile contains invalid KSS."))
}

pub(super) fn theme(args: &[OsString]) -> Result<()> {
    const USAGE: &str = "Invalid theme arguments. See kestrel --help.";
    let preview_path = |tail: &[OsString]| -> Result<Option<std::path::PathBuf>> {
        match tail {
            [] => Ok(None),
            [flag, path] if flag == "--preview" => {
                require_extension(Path::new(path), "png")?;
                Ok(Some(path.into()))
            }
            _ => Err(USAGE.into()),
        }
    };
    match args {
        [op, file, tail @ ..] if op == "inspect" => {
            let dest = preview_path(tail)?;
            let theme = Theme::read(Path::new(file))?;
            let ids = theme.ids().join(",");
            println!(
                "Theme format {}. Elements {ids}. Bundled preview {}",
                if theme.background_ids().is_empty() {
                    1
                } else {
                    2
                },
                theme.preview().is_some()
            );
            if !theme.background_ids().is_empty() {
                println!(
                    "Local background images for {}",
                    theme.background_ids().join(",")
                );
            }
            println!("{}", theme.selected(&ids)?);
            if let Some(path) = dest {
                write_new_file(
                    &path,
                    theme.preview().ok_or("No preview image in this theme.")?,
                )?;
                println!("Saved the author's sample image. Use Studio to render your actual HUD.");
            }
        }
        [op, id, out, e, list, d, root, tail @ ..]
            if op == "export" && e == "--elements" && d == "--data" =>
        {
            let base = Store::open_existing(root)?.resolved(profile_id(id)?)?;
            let (pairs, remainder) = tail.as_chunks::<2>();
            if !remainder.is_empty() {
                return Err(USAGE.into());
            }
            let mut inputs = [None, None, None];
            for pair in pairs {
                let i = match pair[0].to_str() {
                    Some("--preview") => 0,
                    Some("--fps-image") => 1,
                    Some("--keystrokes-image") => 2,
                    _ => return Err(USAGE.into()),
                };
                if inputs[i].is_some() {
                    return Err(USAGE.into());
                }
                let path = Path::new(&pair[1]);
                require_extension(path, "png")?;
                inputs[i] = Some(read_selected_file(
                    path,
                    if i == 0 {
                        4 << 20
                    } else {
                        kestrel_store::BACKGROUND_LIMIT
                    },
                )?);
            }
            Theme::export_with_images(
                Path::new(out),
                &base.kss,
                list.to_str().ok_or(USAGE)?,
                inputs[0].as_deref(),
                &base.backgrounds,
                [inputs[1].as_deref(), inputs[2].as_deref()],
            )?;
            println!(
                "Exported the selected styles and layout. Check any included image before sharing."
            );
        }
        [op, id, file, n, name, e, list, d, root, tail @ ..]
            if op == "import" && n == "--name" && e == "--elements" && d == "--data" =>
        {
            let expected = match tail {
                [] => None,
                [flag, digest] if flag == "--confirm" => Some(digest.to_str().ok_or(USAGE)?),
                _ => return Err(USAGE.into()),
            };
            let (id, name, list) = (
                profile_id(id)?,
                name.to_str().ok_or(USAGE)?,
                list.to_str().ok_or(USAGE)?,
            );
            let mut store = Store::open_existing(root)?;
            let base = store.resolved(id)?;
            let theme = Theme::read(Path::new(file))?;
            let mut copy = store.share(id)?;
            copy.name = name.into();
            copy.kss = theme.apply(&base.kss, list)?;
            copy.backgrounds = theme.overlay_images(&base.backgrounds, list)?;
            let digest = confirmation(&[
                b"theme-v1",
                std::path::absolute(root)?.as_os_str().as_encoded_bytes(),
                std::path::absolute(file)?.as_os_str().as_encoded_bytes(),
                &store.selected().id.to_le_bytes(),
                &store.revision().to_le_bytes(),
                &serde_json::to_vec(&base)?,
                list.as_bytes(),
                theme.digest(),
                &copy.encode()?,
            ]);
            let new_id = store.add(base.folder, copy)?;
            if let Some(pin) = expected {
                if pin != digest {
                    return Err("Theme or destination changed. Preview this import again.".into());
                }
                store.save()?;
                println!("Created profile {new_id} {name:?}. Selection unchanged.");
                println!(
                    "Before the next save use profile undo-copy {new_id} with this receipt and the same data folder."
                );
                println!("Undo receipt {}", receipt(&store, Path::new(root), new_id)?);
            } else {
                println!(
                    "Copy profile {id} as {name:?}. Replace layout and appearance for {list}."
                );
                println!("{}", theme.selected(list)?);
                println!(
                    "Other styles, preferences and plugin choices stay unchanged. No permission grants."
                );
                println!("Repeat with --confirm and the digest to save a separate copy.");
                println!("Confirmation SHA-256 {digest}");
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn backup(args: &[OsString]) -> Result<()> {
    let usage = "Invalid backup or recovery arguments. See kestrel --help.";
    let [op, file, flags @ ..] = args else {
        return Err(usage.into());
    };
    let (data, confirm) = match flags {
        [d, root] if d == "--data" => (root, None),
        [d, root, c, token] | [c, token, d, root]
            if op == "recover" && d == "--data" && c == "--confirm" =>
        {
            (root, Some(token.to_str().ok_or(usage)?))
        }
        _ => return Err(usage.into()),
    };
    let path = Path::new(file);
    let root = Path::new(data);
    require_extension(path, "kbackup")?;
    if op == "backup" {
        let snapshot = ProfileBackup::from_store(root, validate_style)?;
        snapshot.write_new(path)?;
        println!(
            "Saved {} profiles and {} folders. Keep this private, unencrypted file secure.",
            snapshot.profiles().len(),
            snapshot.folder_count()
        );
        println!("Profile data SHA-256 {}", hex(snapshot.checksum()));
        return Ok(());
    }
    let target = ProfileBackup::recovery_target(root)?;
    let snapshot = ProfileBackup::read(path, validate_style)?;
    let digest = confirmation(&[
        b"recover",
        std::path::absolute(path)?.as_os_str().as_encoded_bytes(),
        target.as_os_str().as_encoded_bytes(),
        &snapshot.checksum(),
    ]);
    if let Some(expected) = confirm {
        if expected != digest {
            return Err("Confirmation mismatch. Preview this recovery again.".into());
        }
        snapshot.recover(root)?;
        println!("Recovered profiles. Open Studio with --safe-mode and the same --data directory.");
    } else {
        println!(
            "Recover {} profiles and {} folders into the chosen empty directory.",
            snapshot.profiles().len(),
            snapshot.folder_count()
        );
        for profile in snapshot.profiles() {
            let mark = if profile.id == snapshot.selected_id() {
                " (selected)"
            } else {
                ""
            };
            println!("{} {:?}{mark}", profile.id, profile.name);
        }
        println!("Includes settings, private comments and dependency IDs. No plugins will run.");
        println!("Use only your own backup. The checksum cannot identify its author.");
        println!("Profile data SHA-256 {}", hex(snapshot.checksum()));
        println!("Repeat with --confirm and this digest to create profiles.json.");
        println!("Confirmation SHA-256 {digest}");
    }
    Ok(())
}

pub(super) fn run(args: &[OsString]) -> Result<()> {
    let usage = "Invalid profile arguments. See kestrel --help.";
    if matches!(
        args.first().and_then(|s| s.to_str()),
        Some("backup" | "recover")
    ) {
        return backup(args);
    }
    if let [op, id, flag, token, data, root] = args
        && op == "undo-copy"
        && flag == "--receipt"
        && data == "--data"
    {
        let id = profile_id(id)?;
        let mut store = Store::open_existing(root)?;
        if token.to_str() != Some(receipt(&store, Path::new(root), id)?.as_str()) {
            return Err("Undo receipt mismatch or profiles have changed. Nothing removed.".into());
        }
        store.save_changes(|draft| draft.remove_profile(id))?;
        println!("Removed copy {id}. Selection unchanged.");
        return Ok(());
    }
    let [operation, id, file, n, name, p, list, d, data, tail @ ..] = args else {
        return Err(usage.into());
    };
    if n != "--name" || p != "--parts" || d != "--data" {
        return Err(usage.into());
    }
    let confirm = match tail {
        [] => None,
        [flag, value] if flag == "--confirm" && operation != "export" => {
            Some(value.to_str().ok_or(usage)?)
        }
        _ => return Err(usage.into()),
    };
    let base_id = profile_id(id)?;
    let name = name.to_str().ok_or("Profile name must be valid Unicode.")?;
    let list = list.to_str().ok_or(usage)?;
    let parts = categories(list, operation == "migrate")?;
    let path = Path::new(file);
    match operation.to_str() {
        Some("export" | "import") => require_extension(path, "kprofile")?,
        Some("migrate") => (),
        _ => return Err(usage.into()),
    }
    let mut store = Store::open_existing(data)?;
    let base = store.share(base_id)?;
    if operation == "export" {
        let mut outgoing = base.subset(name, parts)?;
        if parts.style {
            outgoing.kss = public_style(&outgoing.kss)?;
            outgoing.backgrounds =
                kestrel_runtime::theme::share_images(&outgoing.kss, &outgoing.backgrounds)?;
        }
        write_new_file(path, &outgoing.encode()?)?;
        println!("Exported {name:?} ({list}). Inspect the local JSON before sharing.");
        return Ok(());
    }

    let (incoming, source_digest) = if operation == "migrate" {
        let parsed = preview_options(path)?;
        let mut incoming = base.subset(name, parts)?;
        incoming.options = parsed.options;
        if incoming.subset(name, parts)?.options == PersonalOptions::default() {
            return Err("No supported settings found in the chosen categories.".into());
        }
        println!("Skipped {} unrecognized lines.", parsed.skipped);
        // Only supported settings contribute. Never copy or hash unrelated legacy data.
        let digest = Sha256::digest(serde_json::to_vec(&incoming.options)?);
        (incoming, digest)
    } else {
        let bytes = read_selected_file(path, 512 * 1024)?;
        let mut incoming = SharedProfile::preview(&bytes)?;
        if parts.style {
            incoming.kss = public_style(&incoming.kss)?;
            incoming.backgrounds =
                kestrel_runtime::theme::share_images(&incoming.kss, &incoming.backgrounds)?;
        }
        (incoming, Sha256::digest(&bytes))
    };
    let copy = store.preview_copy(base_id, name, &incoming, parts, validate_style)?;
    let profile = store.resolved(base_id)?;
    let digest = confirmation(&[
        operation.as_encoded_bytes(),
        std::path::absolute(data)?.as_os_str().as_encoded_bytes(),
        std::path::absolute(file)?.as_os_str().as_encoded_bytes(),
        &store.selected().id.to_le_bytes(),
        &store.revision().to_le_bytes(),
        &serde_json::to_vec(&profile)?,
        list.as_bytes(),
        &source_digest,
        &copy.encode()?,
    ]);
    // Stage in memory on both paths to enforce the same name and capacity checks.
    // Save compares against the snapshot opened above under the store writer lock.
    if let Some(expected) = confirm {
        if expected != digest {
            return Err("Confirmation mismatch. Preview this transfer again.".into());
        }
        let id = store.add(profile.folder, copy)?;
        store.save()?;
        println!("Created profile {id} {name:?}. Selection unchanged.");
        println!(
            "To remove this copy before the next profile save, use profile undo-copy {id} with --receipt and the same --data directory."
        );
        println!("Undo receipt {}", receipt(&store, Path::new(data), id)?);
    } else {
        store.add(profile.folder, copy.clone())?;
        println!(
            "Preview {name:?} from profile {base_id} {:?} ({list})",
            base.name
        );
        show_changes(&base, &copy, parts);
        println!("To save a new independent copy, repeat with --confirm and this digest.");
        println!("Confirmation SHA-256 {digest}");
    }
    Ok(())
}
