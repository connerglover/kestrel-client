use kestrel_store::{References, ShaderSettings, SharedProfile, Store};
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn transfer(
    root: &Path,
    operation: &str,
    file: &str,
    name: &str,
    parts: &str,
    confirm: Option<&str>,
) -> Result<String, String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kestrel"));
    command.current_dir(root).args([
        "profile", operation, "1", file, "--name", name, "--parts", parts, "--data", "data",
    ]);
    if let Some(digest) = confirm {
        command.args(["--confirm", digest]);
    }
    let out = command.output().unwrap();
    if out.status.success() {
        Ok(String::from_utf8(out.stdout).unwrap())
    } else {
        Err(String::from_utf8(out.stderr).unwrap())
    }
}

fn digest(preview: &str) -> &str {
    preview
        .lines()
        .find_map(|line| line.strip_prefix("Confirmation SHA-256 "))
        .unwrap()
}

#[test]
fn shader_exchange_reviews_replacement_clear_and_category_scope() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path();
    let data = root.join("data");
    let mut store = Store::open(&data).unwrap();
    let source = ShaderSettings {
        sha256: "a".repeat(64),
        preset: "evening".into(),
        overrides: [
            ("fog".into(), json!(true)),
            ("fog_span".into(), json!(128)),
            ("sky_choice".into(), json!(2)),
        ]
        .into(),
    };
    store
        .set_references(
            1,
            References {
                plugins: vec!["private.widget".into()],
                shader: Some("local".into()),
                shader_settings: Some(source.clone()),
                ..Default::default()
            },
        )
        .unwrap();
    store.save().unwrap();
    let pack = "light.kprofile";
    let empty = "plain.kprofile";
    transfer(root, "export", pack, "Light", "shader", None).unwrap();
    transfer(root, "export", empty, "Plain", "bindings", None).unwrap();
    let shared = SharedProfile::preview_file(root.join(pack)).unwrap();
    assert_eq!(shared.references.shader.as_deref(), Some("local"));
    assert_eq!(shared.references.shader_settings.as_ref(), Some(&source));
    assert!(shared.references.plugins.is_empty());
    let plain = SharedProfile::preview_file(root.join(empty)).unwrap();
    assert_eq!(plain.references, References::default());

    let base = ShaderSettings {
        sha256: "b".repeat(64),
        preset: "balanced".into(),
        overrides: [
            ("fog".into(), json!(false)),
            ("exposure".into(), json!(0.25)),
        ]
        .into(),
    };
    store
        .set_shader(1, Some(("daylight", base.clone())))
        .unwrap();
    store.save().unwrap();
    let original = fs::read(data.join("profiles.json")).unwrap();
    let replace = |confirm| transfer(root, "import", pack, "Replace", "shader", confirm);
    let preview = replace(None).unwrap();
    for line in [
        "Shader ID  daylight -> local",
        &format!("Pack SHA-256  {} -> {}", base.sha256, source.sha256),
        "Shader preset  balanced -> evening",
        "Shader override exposure  0.25 -> unset",
        "Shader override fog  false -> true",
        "Shader override fog_span  unset -> 128",
        "Shader override sky_choice  unset -> 2",
        "Shader references cannot fetch, install or authorize packs.",
    ] {
        assert!(preview.contains(line), "{preview}");
    }
    let token = digest(&preview);
    assert!(
        transfer(root, "import", pack, "Replace", "bindings", Some(token))
            .unwrap_err()
            .contains("Confirmation mismatch")
    );
    let mut edited = shared.clone();
    edited
        .references
        .shader_settings
        .as_mut()
        .unwrap()
        .overrides
        .insert("fog_span".into(), json!(64));
    fs::write(root.join(pack), edited.encode().unwrap()).unwrap();
    assert!(
        replace(Some(token))
            .unwrap_err()
            .contains("Confirmation mismatch")
    );
    assert_eq!(fs::read(data.join("profiles.json")).unwrap(), original);
    fs::write(root.join(pack), shared.encode().unwrap()).unwrap();
    replace(Some(token)).unwrap();

    let keep = |confirm| transfer(root, "import", pack, "Keep", "bindings", confirm);
    let unrelated = keep(None).unwrap();
    assert!(!unrelated.contains("Shader"));
    assert!(!unrelated.contains(&source.sha256));
    keep(Some(digest(&unrelated))).unwrap();
    let clear = |confirm| transfer(root, "import", empty, "Clear", "shader", confirm);
    let removal = clear(None).unwrap();
    assert!(removal.contains(&format!("Pack SHA-256  {} -> unset", base.sha256)));
    assert!(removal.contains("Shader preset  balanced -> unset"));
    assert!(removal.contains("Shader override fog  false -> unset"));
    clear(Some(digest(&removal))).unwrap();

    let saved = Store::open_existing(&data).unwrap();
    assert_eq!(saved.selected(), store.selected());
    let refs = |name: &str| {
        &saved
            .profiles()
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .references
    };
    assert_eq!(refs("Replace").shader_settings.as_ref(), Some(&source));
    assert_eq!(refs("Replace").shader.as_deref(), Some("local"));
    assert_eq!(refs("Keep"), &store.selected().references);
    assert_eq!(refs("Clear").shader, None);
    assert_eq!(refs("Clear").shader_settings, None);
    for name in ["Replace", "Keep", "Clear"] {
        assert_eq!(refs(name).plugins, ["private.widget"]);
    }
}
