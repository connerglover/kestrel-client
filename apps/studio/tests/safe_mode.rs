//! Run the installed argument parser in a scratch directory. Always request
//! offscreen capture, even if a flag check regresses.
use std::process::Command;

#[test]
fn safe_mode_refuses_external_inputs_in_both_orders_before_opening_a_store() {
    let root = tempfile::tempdir().unwrap();
    for flag in [
        "--plugins",
        "--fps-plugin",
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
