//! Exercise the timings CLI with deterministic software timestamps.
use kestrel_metrics::{Input, Recorder, Source, Stages, write_new};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::{Duration, Instant},
};

fn timings(path: &Path) -> Output {
    let before = fs::read(path).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .arg("timings")
        .arg(path)
        .output()
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), before);
    result
}

fn export(path: &Path, source: Source) {
    let mut recorder = Recorder::new(source);
    let origin = Instant::now();
    let at = |ms| origin + Duration::from_millis(ms);
    let window = matches!(source, Source::Window);
    if window {
        recorder.input(Input::Tick, at(0), at(1));
        recorder.input(Input::Immediate, at(1), at(2));
    }
    // The first frame draws immediately. Only the second can consume tick input.
    for start in [2, 22] {
        recorder.frame(Stages {
            start: at(start),
            acquired: at(start + 1),
            simulated: at(start + 2),
            drawn: at(start + 3),
            submitted: at(start + 4),
            end: at(start + 5),
            ticks: u8::from(window && start == 22),
        });
    }
    write_new(path, &recorder.finish(true)).unwrap();
}

#[test]
fn timings_reports_window_and_offscreen_exports_without_modifying_them() {
    let dir = tempfile::tempdir().unwrap();
    for (source, name) in [(Source::Window, "window"), (Source::Offscreen, "offscreen")] {
        let path = dir.path().join(format!("private input {name}.json"));
        export(&path, source);
        let output = timings(&path);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.starts_with("Kestrel host CPU timings"));
        assert!(report.contains(&format!(
            "Source {name}. Exit clean. Retained frames 2 of 2."
        )));
        assert!(!report.contains("private input"));
        match source {
            Source::Window => {
                assert!(report.contains("Present return | 2 samples"));
                assert!(
                    report
                        .contains("First immediate input to submit return | 1 samples | 5.000000")
                );
                assert!(
                    report.contains("First tick input to submit return | 1 samples | 26.000000")
                );
                assert!(report.contains("Application FPS | average 50.00"));
            }
            Source::Offscreen => {
                assert!(report.contains("Offscreen wait | 2 samples"));
                assert!(report.contains("Offscreen run | no window presents"));
                assert!(!report.contains("Application FPS"));
            }
        }
    }
}

#[test]
fn timings_rejects_unexpected_content_without_echoing_the_input_or_filename() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private filename.json");
    export(&path, Source::Window);
    let mut log: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    log["frames"][0]["private field"] = "private value".into();
    fs::write(&path, serde_json::to_vec(&log).unwrap()).unwrap();
    let output = timings(&path);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap().trim(),
        "kestrel: Malformed or unsupported CPU timing log."
    );
}
