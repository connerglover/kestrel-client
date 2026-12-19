//! Synthetic timestamps exercise ordering at the recorder boundary.
use kestrel_metrics::{Input, Recorder, Source, Stages};
use std::time::{Duration, Instant};

fn at(base: Instant, us: u64) -> Instant {
    base + Duration::from_micros(us)
}

fn stages(base: Instant, times: [u64; 6], ticks: u8) -> Stages {
    let [start, acquired, simulated, drawn, submitted, end] = times.map(|us| at(base, us));
    Stages {
        start,
        acquired,
        simulated,
        drawn,
        submitted,
        end,
        ticks,
    }
}

// Start with a tick callback carried over a valid zero-tick frame. A bad
// frame must dispose of it as well as every callback since the last frame.
fn reject_then_recover(times: [u64; 6], ticks: u8, callbacks: &[(Input, u64, u64)]) {
    let base = Instant::now();
    let mut recorder = Recorder::new(Source::Window);
    recorder.input(Input::Tick, base, at(base, 1));
    recorder.frame(stages(base, [2, 3, 4, 5, 6, 7], 0));
    for &(kind, start, end) in callbacks {
        recorder.input(kind, at(base, start), at(base, end));
    }
    recorder.frame(stages(base, times, ticks));
    recorder.input(Input::Immediate, at(base, 30), at(base, 31));
    recorder.frame(stages(base, [31, 32, 33, 34, 35, 36], 1));
    recorder.input(Input::Tick, at(base, 36), at(base, 38));
    recorder.frame(stages(base, [38, 39, 40, 41, 42, 43], 1));

    let log = recorder.finish(true);
    assert_eq!(log.total_frames, 4);
    assert_eq!(log.invalid_frames, 1);
    assert_eq!(log.pauses, 0);
    assert_eq!(log.discarded_inputs, 1 + callbacks.len() as u64);
    let [first, recovered, next] = log.frames.as_slice() else {
        panic!("expected the first frame and two recovered frames: {log:?}");
    };
    assert_eq!(
        [first.sequence, recovered.sequence, next.sequence],
        [1, 3, 4]
    );
    assert_eq!(first.interval_ns, None);
    assert!(first.tick.is_none());
    assert_eq!(recovered.interval_ns, None);
    assert!(recovered.tick.is_none());
    let immediate = recovered.immediate.as_ref().unwrap();
    assert_eq!((immediate.count, immediate.handlers_ns), (1, 1_000));
    assert_eq!(immediate.first_to_submit_ns, 5_000);
    assert_eq!(next.interval_ns, Some(7_000));
    assert!(next.immediate.is_none());
    let tick = next.tick.as_ref().unwrap();
    assert_eq!((tick.count, tick.handlers_ns), (1, 2_000));
    assert_eq!(tick.last_to_submit_ns, 6_000);
}

const ORDERED: [u64; 6] = [15, 16, 17, 18, 19, 20];

#[test]
fn each_inverted_stage_and_excess_tick_count_breaks_cadence() {
    let pending = [(Input::Immediate, 8, 9), (Input::Tick, 10, 11)];
    for i in 0..5 {
        let mut inverted = ORDERED;
        inverted.swap(i, i + 1);
        reject_then_recover(inverted, 1, &pending);
    }
    for ticks in [11, u8::MAX] {
        reject_then_recover(ORDERED, ticks, &pending);
    }
}

#[test]
fn frame_may_not_overlap_or_repeat_the_previous_end() {
    // Previous frame ended at 7. The first case still ends strictly later.
    reject_then_recover([6, 8, 9, 10, 11, 12], 1, &[]);
    reject_then_recover([7; 6], 1, &[]);
    reject_then_recover([6; 6], 1, &[]);
}

#[test]
fn callback_order_is_global_even_when_no_tick_would_consume_it() {
    for first in [Input::Immediate, Input::Tick] {
        for second in [Input::Immediate, Input::Tick] {
            // A subsequent well-ordered handler must not mask the overlap.
            reject_then_recover(
                ORDERED,
                0,
                &[(first, 8, 11), (second, 10, 12), (first, 13, 14)],
            );
        }
        // Cross the previous frame, reverse a callback, or run into or
        // entirely beyond the next frame's start.
        for (start, end) in [(6, 8), (10, 9), (14, 16), (16, 17)] {
            reject_then_recover(ORDERED, 0, &[(first, start, end)]);
        }
    }
}

#[test]
fn touching_boundaries_zero_duration_stages_and_ten_ticks_are_valid() {
    let base = Instant::now();
    let mut recorder = Recorder::new(Source::Window);
    recorder.frame(stages(base, [1; 6], 0));
    recorder.input(Input::Immediate, at(base, 1), at(base, 2));
    recorder.input(Input::Tick, at(base, 2), at(base, 2));
    recorder.frame(stages(base, [2; 6], 10));
    let log = recorder.finish(true);
    assert_eq!(log.invalid_frames, 0);
    assert_eq!(log.discarded_inputs, 0);
    let frame = &log.frames[1];
    assert_eq!(frame.ticks, 10);
    assert_eq!(frame.interval_ns, Some(1_000));
    assert_eq!(frame.immediate.as_ref().unwrap().handlers_ns, 1_000);
    assert_eq!(frame.tick.as_ref().unwrap().first_to_submit_ns, 0);
}
