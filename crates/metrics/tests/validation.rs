//! Begin with a real recorder round trip so each rejection isolates a change
//! to a log that the same public reader already accepted.
use kestrel_metrics::{Input, Log, Recorder, Source, Stages, parse};
use std::time::{Duration, Instant};

fn sample() -> Log {
    let origin = Instant::now();
    let at = |us| origin + Duration::from_micros(us);
    let frame = |us: u64, ticks| Stages {
        start: at(us),
        acquired: at(us + 10),
        simulated: at(us + 20),
        drawn: at(us + 30),
        submitted: at(us + 40),
        end: at(us + 50),
        ticks,
    };
    let mut recorder = Recorder::new(Source::Window);
    recorder.frame(frame(0, 1));
    recorder.input(Input::Tick, at(60), at(70));
    recorder.input(Input::Immediate, at(80), at(85));
    recorder.frame(frame(100, 0));
    recorder.frame(frame(200, 0));
    recorder.input(Input::Tick, at(260), at(265));
    recorder.input(Input::Immediate, at(270), at(275));
    recorder.input(Input::Immediate, at(280), at(285));
    recorder.frame(frame(300, 1));
    let bytes = serde_json::to_vec(&recorder.finish(true)).unwrap();
    let log = parse(&bytes).expect("recorder output must parse");
    assert_eq!(serde_json::to_vec(&log).unwrap(), bytes);
    log
}

fn rejects(mut log: Log, change: impl FnOnce(&mut Log)) {
    change(&mut log);
    let bytes = serde_json::to_vec(&log).unwrap();
    assert!(parse(&bytes).is_none(), "accepted {log:?}");
}

#[test]
fn tick_batch_can_span_multiple_zero_tick_frames() {
    let log = sample();
    assert_eq!(log.total_frames, 4);
    assert!(log.frames[1].tick.is_none());
    assert!(log.frames[2].tick.is_none());
    let last = &log.frames[3];
    assert_eq!(last.interval_ns, Some(100_000));
    let tick = last.tick.as_ref().unwrap();
    assert_eq!(tick.count, 2);
    assert_eq!(tick.handlers_ns, 15_000);
    assert_eq!(tick.first_to_submit_ns, 280_000);
    assert_eq!(tick.last_to_submit_ns, 80_000);
    let immediate = last.immediate.as_ref().unwrap();
    assert_eq!(immediate.count, 2);
    assert_eq!(immediate.handlers_ns, 10_000);
    assert_eq!(immediate.first_to_submit_ns, 70_000);
    assert_eq!(immediate.last_to_submit_ns, 60_000);
}

#[test]
fn batch_count_must_agree_with_the_timestamps() {
    for tick in [false, true] {
        for count in [0, 1] {
            rejects(sample(), |log| {
                let f = &mut log.frames[3];
                let batch = if tick { &mut f.tick } else { &mut f.immediate };
                batch.as_mut().unwrap().count = count;
            });
        }
    }
}

#[test]
fn rejects_reversed_or_unreachable_callback_starts() {
    rejects(sample(), |log| {
        let batch = log.frames[3].tick.as_mut().unwrap();
        batch.last_to_submit_ns = batch.first_to_submit_ns + 1;
    });
    rejects(sample(), |log| {
        // Submitting requires 40 us of frame work after the last callback.
        log.frames[3].immediate.as_mut().unwrap().last_to_submit_ns = 39_999;
    });
    rejects(sample(), |log| {
        // The prior frame ended 90 us before this submission.
        log.frames[3].immediate.as_mut().unwrap().first_to_submit_ns = 90_001;
    });
    rejects(sample(), |log| log.frames[3].ticks = 0);
}

#[test]
fn handlers_must_fit_before_frame_start_without_overlapping() {
    rejects(sample(), |log| {
        // One callback started 20 us before frame start.
        log.frames[1].immediate.as_mut().unwrap().handlers_ns = 20_001;
    });
    rejects(sample(), |log| {
        // Both batches fit individually, but 35 + 10 us cannot fit into
        // the 40 us available since the first of these callbacks began.
        let tick = log.frames[3].tick.as_mut().unwrap();
        tick.count = 1;
        tick.first_to_submit_ns = tick.last_to_submit_ns;
        tick.handlers_ns = 35_000;
    });
}

#[test]
fn arithmetic_overflow_cannot_wrap_into_a_valid_budget() {
    rejects(sample(), |log| log.frames[0].acquire_ns = u64::MAX);
    rejects(sample(), |log| {
        log.frames[1].immediate.as_mut().unwrap().handlers_ns = u64::MAX;
    });
    rejects(sample(), |log| {
        log.frames[3].tick.as_mut().unwrap().count = u64::MAX;
    });
    rejects(sample(), |log| log.discarded_inputs = u64::MAX);
    rejects(sample(), |log| {
        // Wrapping addition would falsely reconcile the four retained frames.
        log.invalid_frames = u64::MAX;
        log.evicted_frames = 1;
    });
}

#[test]
fn retained_frames_must_reconcile_with_the_recorded_totals() {
    rejects(sample(), |log| log.total_frames += 1);
    rejects(sample(), |log| log.invalid_frames += 1);
    rejects(sample(), |log| log.evicted_frames += 1);
    rejects(sample(), |log| log.pauses = log.total_frames + 1);
    rejects(sample(), |log| {
        log.frames.pop();
        log.evicted_frames = 1; // FIFO was far below its capacity.
    });
}

#[test]
fn sequences_and_intervals_must_describe_one_possible_history() {
    rejects(sample(), |log| log.frames[0].sequence = 0);
    rejects(sample(), |log| log.frames[2].sequence = 2);
    rejects(sample(), |log| log.frames.swap(1, 2));
    rejects(sample(), |log| log.frames[3].sequence = 5);
    rejects(sample(), |log| log.frames[0].interval_ns = Some(100_000));
    rejects(sample(), |log| log.frames[2].interval_ns = None);
    rejects(sample(), |log| log.frames[2].interval_ns = Some(0));
    rejects(sample(), |log| {
        // The omitted invalid frame must also break the cadence.
        log.total_frames += 1;
        log.invalid_frames += 1;
        log.frames[3].sequence += 1;
    });
}
