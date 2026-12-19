//! Only relative software durations and aggregate callback counts may leave the recorder.
use kestrel_metrics::{Input, Recorder, Source, Stages, parse, write_new};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const SOURCES: [(Source, &str); 2] = [(Source::Window, "window"), (Source::Offscreen, "offscreen")];

fn export(path: &Path, source: Source, origin: Instant) -> Vec<u8> {
    let at = |us| origin + Duration::from_micros(us);
    let frame = |start, ticks| Stages {
        start: at(start),
        acquired: at(start + 1),
        simulated: at(start + 3),
        drawn: at(start + 6),
        submitted: at(start + 10),
        end: at(start + 15),
        ticks,
    };
    let mut recorder = Recorder::new(source);
    recorder.input(Input::Tick, at(1), at(3));
    recorder.input(Input::Immediate, at(5), at(6));
    recorder.input(Input::Immediate, at(7), at(9));
    recorder.frame(frame(10, 0));
    recorder.input(Input::Tick, at(28), at(31));
    recorder.frame(frame(40, 1));
    recorder.input(Input::Immediate, at(60), at(61));
    write_new(path, &recorder.finish(true)).unwrap();
    let bytes = fs::read(path).unwrap();
    assert!(parse(&bytes).is_some());
    bytes
}

#[test]
fn exported_fields_and_values_are_limited_to_the_timing_schema() {
    let dir = tempfile::tempdir().unwrap();
    for (source, name) in SOURCES {
        let path = dir.path().join(format!("private-device-{name}.json"));
        let bytes = export(&path, source, Instant::now());
        // The complete allowlist includes both populated batches and nulls.
        // Pin values too: a device ID, key name, coordinate or absolute time
        // cannot replace an allowed metric without failing this comparison.
        let allowed = json!({
            "schema": "kestrel.host.cpu.v1", "source": name, "clean_exit": true,
            "total_frames": 2, "invalid_frames": 0, "evicted_frames": 0,
            "discarded_inputs": 1, "pauses": 0,
            "frames": [
                {
                    "sequence": 1, "interval_ns": null, "ticks": 0,
                    "acquire_ns": 1000, "simulate_ns": 2000, "draw_ns": 3000,
                    "submit_ns": 4000, "finish_ns": 5000,
                    "immediate": {
                        "count": 2, "handlers_ns": 3000,
                        "first_to_submit_ns": 15000, "last_to_submit_ns": 13000
                    },
                    "tick": null
                },
                {
                    "sequence": 2, "interval_ns": 30000, "ticks": 1,
                    "acquire_ns": 1000, "simulate_ns": 2000, "draw_ns": 3000,
                    "submit_ns": 4000, "finish_ns": 5000,
                    "immediate": null,
                    "tick": {
                        "count": 2, "handlers_ns": 5000,
                        "first_to_submit_ns": 49000, "last_to_submit_ns": 22000
                    }
                }
            ]
        });
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), allowed);
    }
}

#[test]
fn shifting_the_monotonic_origin_and_destination_leaves_every_byte_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let origin = Instant::now();
    let shifted = origin + Duration::new(86_401, 123_456_700);
    for (source, name) in SOURCES {
        let first = export(
            &dir.path().join(format!("alpha-{name}.json")),
            source,
            origin,
        );
        let later = export(
            &dir.path().join(format!("beta-{name}.json")),
            source,
            shifted,
        );
        assert_eq!(first, later);
    }
}
