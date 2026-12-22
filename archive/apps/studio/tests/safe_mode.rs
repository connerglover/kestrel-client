//! Run the installed argument parser in a scratch directory. Always request
//! offscreen capture, even if a flag check regresses.
use std::process::Command;

#[test]
fn managed_session_checks_the_requested_version_before_opening_a_store() {
    use kestrel_runtime::{library::Library, package};
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let module = wat::parse_str(
        r#"(module (func (export "kestrel_fps_v1") (param i32) (result i32) local.get 0))"#,
    )
    .unwrap();
    let mut metadata = package::Metadata {
        id: "fixture.fps".into(),
        name: "Counter".into(),
        publisher: "Test".into(),
        version: "1.0.0".into(),
        sdk_version: package::SDK_VERSION.into(),
        host_requirement: format!("={}", package::HOST_VERSION),
    };
    let bytes = package::encode(&metadata, &module).unwrap();
    let digest = package::sha256_hex(&bytes);
    let source = dir.join("source.kplugin");
    fs::write(&source, &bytes).unwrap();
    let library = Library::open(dir).unwrap();
    let name = library.install(&source, &digest).unwrap();
    metadata.version = "2.0.0".into();
    let other = package::encode(&metadata, &module).unwrap();
    fs::write(dir.join(&name), &other).unwrap();

    let reject = |extra: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_kestrel-studio"))
            .current_dir(dir)
            .args([
                "--data",
                "data",
                "--capture",
                "unexpected.png",
                "--plugins",
                ".",
                "--allow-installed-fps",
                &digest,
            ])
            .args(extra)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!dir.join("data").exists());
        assert!(!dir.join("unexpected.png").exists());
        String::from_utf8(out.stderr).unwrap()
    };
    assert!(reject(&[]).contains("differs from the approved"));
    assert!(
        reject(&["--fps-plugin", "source.kplugin", "--sha256", &digest]).contains("Choose one")
    );
    assert!(reject(&["--allow-installed-fps", &digest]).contains("Usage"));
    library
        .remove(&digest, Some(&package::sha256_hex(&other)))
        .unwrap();
    assert!(reject(&[]).contains("absent"));
}

#[test]
fn safe_mode_refuses_external_inputs_in_both_orders_before_opening_a_store() {
    let root = tempfile::tempdir().unwrap();
    for flag in [
        "--plugins",
        "--fps-plugin",
        "--allow-installed-fps",
        "--sha256",
        "--resource-pack",
        "--hud-font",
        "--base-assets",
    ] {
        for args in [
            ["--safe-mode", flag, "unused"],
            [flag, "unused", "--safe-mode"],
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_kestrel-studio"))
                .current_dir(root.path())
                .args(["--capture", "unexpected.png", "--data", "data"])
                .args(args)
                .output()
                .unwrap();
            assert!(!out.status.success());
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("Safe mode rejects"),
                "{args:?} {out:?}"
            );
            assert_eq!(root.path().read_dir().unwrap().count(), 0);
        }
    }
}

#[test]
fn missing_directory_cannot_swallow_safe_mode_and_launch_with_guests_enabled() {
    let root = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kestrel-studio"))
        .current_dir(root.path())
        .args(["--capture", "unexpected.png", "--data", "--safe-mode"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Expected local data directory"));
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[test]
fn clean_capture_args_reject_conflicts_and_missing_store_without_creating_output() {
    let root = tempfile::tempdir().unwrap();
    let capture = ["--capture", "unused.png"];
    let theme = ["--preview-theme", "unused.ktheme", "--elements", "fps"];
    for (args, expected) in [
        ([capture.as_slice(), &theme[..2]].concat(), "together"),
        (
            [capture.as_slice(), &["--hud-only", "--safe-mode"]].concat(),
            "reject",
        ),
        ([capture.as_slice(), &theme[2..]].concat(), "together"),
        (
            [capture.as_slice(), theme.as_slice(), &["--safe-mode"]].concat(),
            "reject",
        ),
        (
            [
                capture.as_slice(),
                theme.as_slice(),
                &["--fps-plugin", "unused"],
            ]
            .concat(),
            "reject",
        ),
        (
            [
                capture.as_slice(),
                theme.as_slice(),
                &["--plugins", "unused"],
            ]
            .concat(),
            "reject",
        ),
        (
            [theme.as_slice(), &["--cpu-log", "unused.json"]].concat(),
            "require --capture",
        ),
        (theme.to_vec(), "require --capture"),
        (["--hud-only"].to_vec(), "require --capture"),
        ([capture.as_slice(), &["--hud-only"]].concat(), ""),
        ([capture.as_slice(), theme.as_slice()].concat(), ""),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_kestrel-studio"))
            .current_dir(root.path())
            .args(["--data", "data"])
            .args(&args)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} {out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(expected),
            "{args:?} {out:?}"
        );
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }
}
