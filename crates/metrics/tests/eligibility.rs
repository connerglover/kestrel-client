//! Deterministic callback-to-submit timings, without sleeping or a window.
use kestrel_metrics::{Batch, Input, Log, Recorder, Source, Stages, parse};
use std::time::{Duration, Instant};

fn frame(origin: Instant, start: u64, ticks: u8) -> Stages {
    let at = |offset: u64| origin + Duration::from_nanos(start + offset);
    Stages {
        start: at(0),
        acquired: at(3),
        simulated: at(12),
        drawn: at(28),
        submitted: at(35),
        end: at(45),
        ticks,
    }
}

fn batch(b: &Option<Batch>) -> (u64, u64, u64, u64) {
    let b = b.as_ref().expect("missing callback batch");
    (
        b.count,
        b.handlers_ns,
        b.first_to_submit_ns,
        b.last_to_submit_ns,
    )
}

fn round_trip(recorder: Recorder) -> Log {
    let log = recorder.finish(true);
    let bytes = serde_json::to_vec(&log).unwrap();
    let parsed = parse(&bytes).expect("recorder output must pass the strict reader");
    assert_eq!(serde_json::to_vec(&parsed).unwrap(), bytes);
    assert!(parsed.clean_exit);
    assert_eq!(parsed.invalid_frames, 0);
    assert_eq!(parsed.discarded_inputs, 0);
    assert_eq!(parsed.total_frames, parsed.frames.len() as u64);
    parsed
}

#[test]
fn interleaved_callbacks_wait_for_their_own_first_eligible_frame() {
    let origin = Instant::now();
    let at = |ns| origin + Duration::from_nanos(ns);
    let mut recorder = Recorder::new(Source::Window);
    recorder.input(Input::Tick, at(1), at(8));
    recorder.input(Input::Immediate, at(11), at(13));
    recorder.input(Input::Tick, at(30), at(37));
    recorder.input(Input::Immediate, at(52), at(63));
    recorder.frame(frame(origin, 100, 0));
    recorder.input(Input::Immediate, at(160), at(163));
    recorder.input(Input::Tick, at(180), at(185));
    recorder.frame(frame(origin, 200, 0));
    recorder.input(Input::Tick, at(249), at(251));
    recorder.input(Input::Immediate, at(270), at(279));
    recorder.frame(frame(origin, 300, 4));
    recorder.frame(frame(origin, 400, 1));

    let log = round_trip(recorder);
    let [first, second, catch_up, idle] = log.frames.as_slice() else {
        panic!("expected four frames");
    };
    assert_eq!(first.interval_ns, None);
    assert_eq!(batch(&first.immediate), (2, 13, 124, 83));
    assert!(first.tick.is_none());
    assert_eq!(batch(&second.immediate), (1, 3, 75, 75));
    assert!(second.tick.is_none());
    // The frame submits at 335 ns and ends at 345 ns. Four simulation
    // ticks consume one batch, with no multiplication of callback time.
    assert_eq!(catch_up.ticks, 4);
    assert_eq!(catch_up.interval_ns, Some(100));
    assert_eq!(batch(&catch_up.tick), (4, 21, 334, 86));
    assert_eq!(batch(&catch_up.immediate), (1, 9, 65, 65));
    assert!(idle.tick.is_none() && idle.immediate.is_none());
    for f in &log.frames {
        assert_eq!(
            [
                f.acquire_ns,
                f.simulate_ns,
                f.draw_ns,
                f.submit_ns,
                f.finish_ns
            ],
            [3, 9, 16, 7, 10]
        );
    }
}

#[test]
fn tick_latency_can_span_seconds_and_the_next_batch_starts_fresh() {
    let origin = Instant::now();
    let at = |ns| origin + Duration::from_nanos(ns);
    let mut recorder = Recorder::new(Source::Window);
    let later = 5_000_000_000_u64;
    recorder.frame(frame(origin, 10, 1));
    recorder.input(Input::Tick, at(55), at(60));
    recorder.frame(frame(origin, 100, 0));
    recorder.frame(frame(origin, later, 0));
    // Legal boundary cases: a callback begins at the preceding frame end,
    // and the last callback finishes exactly when acquisition begins.
    recorder.input(Input::Immediate, at(later + 45), at(later + 90));
    recorder.input(Input::Tick, at(later + 90), at(later + 100));
    recorder.frame(frame(origin, later + 100, 10));
    recorder.input(Input::Tick, at(later + 151), at(later + 158));
    recorder.frame(frame(origin, later + 210, 1));

    let log = round_trip(recorder);
    assert_eq!(log.frames.len(), 5);
    assert!(log.frames[..3].iter().all(|f| f.tick.is_none()));
    assert_eq!(log.frames[2].interval_ns, Some(later - 100));
    let caught = &log.frames[3];
    assert_eq!(caught.interval_ns, Some(100));
    assert_eq!(batch(&caught.tick), (2, 15, later + 80, 45));
    assert_eq!(batch(&caught.immediate), (1, 45, 90, 90));
    let next = &log.frames[4];
    assert_eq!(next.interval_ns, Some(110));
    assert_eq!(batch(&next.tick), (1, 7, 94, 94));
    assert!(next.immediate.is_none());
}
