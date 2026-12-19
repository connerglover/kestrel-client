//! Exercise the same serialized log and report boundary as the timings CLI.
use kestrel_metrics::{Input, Recorder, Source, Stages, report};
use std::time::{Duration, Instant};

fn text(recorder: Recorder, clean: bool) -> String {
    let bytes = serde_json::to_vec(&recorder.finish(clean)).unwrap();
    report(&bytes).expect("recorder output should be reportable")
}

fn stage(start: Instant, acquire: Duration) -> Stages {
    let acquired = start + acquire;
    Stages {
        start,
        acquired,
        simulated: acquired,
        drawn: acquired + Duration::from_millis(2),
        submitted: acquired + Duration::from_millis(5),
        end: acquired + Duration::from_millis(9),
        ticks: 0,
    }
}

#[test]
fn nearest_rank_sorts_retained_frames_and_keeps_nanosecond_precision() {
    let mut log = Recorder::new(Source::Window);
    let mut now = Instant::now();
    for n in (1..=101).rev() {
        let sample = stage(now, Duration::from_nanos(n * 1_000_001));
        now = sample.end;
        log.frame(sample);
    }
    let out = text(log, true);
    // Ranks 51, 96 and 100 of 101, including the opening frame.
    for row in [
        "Acquire | 101 samples | 51.000051 / 96.000096 / 100.000100",
        "Simulation | 101 samples | 0.000000 / 0.000000 / 0.000000",
        "Draw | 101 samples | 2.000000 / 2.000000 / 2.000000",
        "Submit | 101 samples | 3.000000 / 3.000000 / 3.000000",
        "Present return | 101 samples | 4.000000 / 4.000000 / 4.000000",
        "Frame start to end | 101 samples | 60.000051 / 105.000096 / 109.000100",
    ] {
        assert!(out.lines().any(|line| line == row), "missing {row}\n{out}");
    }
    assert!(out.contains("Software present cadence | intervals 100"));
    assert!(!out.contains("incomplete coverage"));
}

#[test]
fn split_tick_waits_before_ranking_and_keep_callback_classes_separate() {
    let mut log = Recorder::new(Source::Window);
    let origin = Instant::now();
    let at = |ms| origin + Duration::from_millis(ms);
    for (kind, start, end) in [
        (Input::Tick, 1, 2),
        (Input::Immediate, 4, 5),
        (Input::Tick, 10, 12),
        (Input::Immediate, 14, 17),
    ] {
        log.input(kind, at(start), at(end));
    }
    log.frame(Stages {
        start: at(20),
        acquired: at(22),
        simulated: at(23),
        drawn: at(25),
        submitted: at(28),
        end: at(33),
        ticks: 2,
    });
    log.input(Input::Tick, at(39), at(40));
    log.frame(Stages {
        start: at(40),
        acquired: at(41),
        simulated: at(54),
        drawn: at(59),
        submitted: at(61),
        end: at(65),
        ticks: 1,
    });
    let out = text(log, true);
    // The longest wait (21 ms) coincides with the shortest work (6 ms).
    // Subtracting independently ranked submit and work times gives 7 ms.
    for row in [
        "Simulation ran 3 ticks across 2 frames.",
        "Immediate callbacks 2 across 1 frame",
        "Tick callbacks 3 across 2 frames. Additional callbacks grouped into those frames 1.",
        "Immediate handlers (sum per frame) | 1 samples | 4.000000",
        "First immediate input to submit return | 1 samples | 24.000000",
        "Last immediate input to submit return | 1 samples | 14.000000",
        "Tick handlers (sum per frame) | 2 samples | 1.000000 / 3.000000 / 3.000000",
        "First tick input to submit return | 2 samples | 22.000000 / 27.000000 / 27.000000",
        "Last tick input to submit return | 2 samples | 18.000000 / 22.000000 / 22.000000",
        "First tick input to tick entry | 2 samples | 2.000000 / 21.000000 / 21.000000",
        "Last tick input to tick entry | 2 samples | 2.000000 / 12.000000 / 12.000000",
        "Tick entry to submit return | 2 samples | 6.000000 / 20.000000 / 20.000000",
    ] {
        assert!(out.contains(row), "missing {row}\n{out}");
    }
}

#[test]
fn offscreen_waits_are_neither_window_presents_nor_input_measurements() {
    let mut log = Recorder::new(Source::Offscreen);
    let origin = Instant::now();
    for ms in [0, 20] {
        log.frame(stage(origin + Duration::from_millis(ms), Duration::ZERO));
    }
    let out = text(log, true);
    assert!(out.contains("Source offscreen. Exit clean. Retained frames 2 of 2."));
    assert!(out.contains("Offscreen wait | 2 samples | 4.000000"));
    assert!(!out.contains("Present return"));
    assert!(!out.contains("Application FPS"));
    assert!(!out.contains("Software present cadence"));
    assert!(out.contains("Immediate callbacks 0"));
    assert!(out.contains("Tick callbacks 0"));
    for label in [
        "Immediate handlers (sum per frame)",
        "Tick handlers (sum per frame)",
        "First immediate input to submit return",
        "Last tick input to submit return",
        "Tick entry to submit return",
    ] {
        assert!(out.contains(&format!("{label} | 0 samples | unavailable")));
    }
}

#[test]
fn incomplete_exit_lost_frames_and_abandoned_callbacks_each_limit_coverage() {
    let now = Instant::now();
    let new_run = || {
        let mut log = Recorder::new(Source::Window);
        log.frame(stage(now, Duration::ZERO));
        log
    };
    let interrupted = text(new_run(), false);
    assert!(interrupted.contains("Exit incomplete."));
    assert!(interrupted.contains("incomplete coverage"));

    let mut lost = new_run();
    lost.frame(stage(now, Duration::ZERO));
    let rejected = text(lost, true);
    assert!(rejected.contains("Retained frames 1 of 2."));
    assert!(rejected.contains("Invalid frames 1."));
    assert!(rejected.contains("incomplete coverage"));

    let mut pending = new_run();
    let at = now + Duration::from_millis(10);
    pending.input(Input::Tick, at, at);
    let discarded = text(pending, true);
    assert!(discarded.contains("Discarded inputs 1."));
    assert!(discarded.contains("Tick callbacks 0"));
    assert!(discarded.contains("incomplete coverage"));
}
