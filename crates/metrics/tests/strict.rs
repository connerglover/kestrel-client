use kestrel_metrics::{Input, Log, Recorder, Source, Stages, parse, report};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn recorded(source: Source) -> Log {
    let mut recorder = Recorder::new(source);
    let origin = Instant::now();
    let at = |ns| origin + Duration::from_nanos(ns);
    recorder.input(Input::Immediate, at(0), at(2));
    recorder.input(Input::Tick, at(3), at(6));
    for (start, ticks) in [(10, 1), (20, 0)] {
        recorder.frame(Stages {
            start: at(start),
            acquired: at(start + 1),
            simulated: at(start + 2),
            drawn: at(start + 3),
            submitted: at(start + 4),
            end: at(start + 5),
            ticks,
        });
    }
    recorder.finish(true)
}

fn fixture() -> Value {
    serde_json::to_value(recorded(Source::Window)).unwrap()
}

fn reject(bytes: &[u8]) {
    assert!(parse(bytes).is_none(), "accepted malformed log");
    assert!(report(bytes).is_none(), "reported malformed log");
}

#[test]
fn recorder_wire_format_round_trips_both_sources_and_explicit_nulls() {
    for (source, label) in [(Source::Window, "window"), (Source::Offscreen, "offscreen")] {
        let log = recorded(source);
        let expected = json!({
            "schema": "kestrel.host.cpu.v1", "source": label, "clean_exit": true,
            "total_frames": 2, "invalid_frames": 0, "evicted_frames": 0,
            "discarded_inputs": 0, "pauses": 0,
            "frames": [
                {
                    "sequence": 1, "interval_ns": null, "ticks": 1,
                    "acquire_ns": 1, "simulate_ns": 1, "draw_ns": 1,
                    "submit_ns": 1, "finish_ns": 1,
                    "immediate": {"count": 1, "handlers_ns": 2,
                                  "first_to_submit_ns": 14, "last_to_submit_ns": 14},
                    "tick": {"count": 1, "handlers_ns": 3,
                             "first_to_submit_ns": 11, "last_to_submit_ns": 11}
                },
                {
                    "sequence": 2, "interval_ns": 10, "ticks": 0,
                    "acquire_ns": 1, "simulate_ns": 1, "draw_ns": 1,
                    "submit_ns": 1, "finish_ns": 1,
                    "immediate": null, "tick": null
                }
            ]
        });
        assert_eq!(serde_json::to_value(&log).unwrap(), expected);
        for bytes in [
            serde_json::to_vec(&log).unwrap(),
            serde_json::to_vec_pretty(&expected).unwrap(),
        ] {
            let parsed = parse(&bytes).expect("recorder output must be readable");
            assert_eq!(serde_json::to_value(parsed).unwrap(), expected);
        }
    }
}

#[test]
fn fields_are_required_and_unknown_fields_are_forbidden_at_every_depth() {
    let original = fixture();
    for path in [
        "",
        "/frames/0",
        "/frames/1",
        "/frames/0/immediate",
        "/frames/0/tick",
    ] {
        let object = original.pointer(path).unwrap().as_object().unwrap();
        for field in object.keys() {
            let mut value = original.clone();
            let map = value.pointer_mut(path).unwrap().as_object_mut().unwrap();
            map.remove(field).unwrap();
            reject(&serde_json::to_vec(&value).unwrap());
        }
        let mut value = original.clone();
        value.pointer_mut(path).unwrap()["extra"] = json!(null);
        reject(&serde_json::to_vec(&value).unwrap());
    }
}

#[test]
fn duplicate_members_are_rejected_before_json_map_conversion() {
    let original = serde_json::to_string(&fixture()).unwrap();
    // Each redundant value is identical. Last-value-wins decoding would
    // produce a fully valid log in every case.
    for (key, duplicate) in [
        (r#""pauses":0"#, r#""pauses":0,"pauses":0"#),
        (r#""ticks":1"#, r#""ticks":1,"ticks":1"#),
        (
            r#""interval_ns":null"#,
            r#""interval_ns":null,"interval_ns":null"#,
        ),
        (r#""count":1"#, r#""count":1,"co\u0075nt":1"#),
        (r#""handlers_ns":3"#, r#""handlers_ns":3,"handlers_ns":3"#),
    ] {
        let invalid = original.replacen(key, duplicate, 1);
        assert_ne!(invalid, original);
        reject(invalid.as_bytes());
    }
}

#[test]
fn only_named_objects_are_valid_for_log_frame_and_batch() {
    let original = fixture();
    for (path, fields) in [
        (
            "",
            &[
                "schema",
                "source",
                "clean_exit",
                "total_frames",
                "invalid_frames",
                "evicted_frames",
                "discarded_inputs",
                "pauses",
                "frames",
            ][..],
        ),
        (
            "/frames/0",
            &[
                "sequence",
                "interval_ns",
                "acquire_ns",
                "simulate_ns",
                "draw_ns",
                "submit_ns",
                "finish_ns",
                "ticks",
                "immediate",
                "tick",
            ][..],
        ),
        (
            "/frames/0/tick",
            &[
                "count",
                "handlers_ns",
                "first_to_submit_ns",
                "last_to_submit_ns",
            ][..],
        ),
    ] {
        let mut value = original.clone();
        let object = value.pointer_mut(path).unwrap();
        *object = Value::Array(fields.iter().map(|&name| object[name].clone()).collect());
        reject(&serde_json::to_vec(&value).unwrap());
    }
}

#[test]
fn wrong_schema_source_and_types_do_not_coerce() {
    for (path, bad) in [
        ("/schema", json!("kestrel.host.cpu.v2")),
        ("/schema", json!("kestrel.host.cpu.v1 ")),
        ("/source", json!("Window")),
        ("/source", json!({"window": null})),
        ("/clean_exit", json!(1)),
        ("/total_frames", json!("2")),
        ("/frames/0/sequence", json!(1.0)),
        ("/frames/0/ticks", json!(257)),
        ("/frames/0/tick/handlers_ns", json!(-1)),
    ] {
        let mut value = fixture();
        *value.pointer_mut(path).unwrap() = bad;
        reject(&serde_json::to_vec(&value).unwrap());
    }
}

#[test]
fn truncated_trailing_invalid_utf8_and_oversize_inputs_fail_closed() {
    let mut bytes = serde_json::to_vec(&fixture()).unwrap();
    reject(&[]);
    reject(&bytes[..bytes.len() - 1]);
    reject(&[bytes.as_slice(), b"{}"].concat());
    reject(&[bytes.as_slice(), &[0xff]].concat());

    // Legal whitespace keeps the JSON valid across the byte boundary.
    bytes.resize(2 * 1024 * 1024, b' ');
    assert!(parse(&bytes).is_some());
    bytes.push(b' ');
    reject(&bytes);
}

#[test]
fn the_frame_limit_is_independent_of_the_byte_limit() {
    let mut value = fixture();
    let frames = value["frames"].as_array_mut().unwrap();
    for sequence in 3..=2000 {
        let mut next = frames[1].clone();
        next["sequence"] = json!(sequence);
        frames.push(next);
    }
    value["total_frames"] = json!(2000);
    assert!(parse(&serde_json::to_vec(&value).unwrap()).is_some());
    let mut extra = value["frames"][1].clone();
    extra["sequence"] = json!(2001);
    value["frames"].as_array_mut().unwrap().push(extra);
    value["total_frames"] = json!(2001);
    let bytes = serde_json::to_vec(&value).unwrap();
    assert!(bytes.len() < 2 * 1024 * 1024);
    reject(&bytes);
}
