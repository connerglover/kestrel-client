use kestrel_metrics::{Input, LIMIT, Log, Recorder, Source, Stages, parse};
use std::time::{Duration, Instant};

use Input::{Immediate, Tick};

// Times are offsets from a shared origin. Tick callbacks may wait through
// several submissions while immediate callbacks belong to the first one.
fn recorded(events: &[(Input, u64, u64)], wait: usize) -> Log {
    let mut recorder = Recorder::new(Source::Window);
    let origin = Instant::now();
    let at = |ns| origin + Duration::from_nanos(ns);
    for &(kind, start, end) in events {
        recorder.input(kind, at(start), at(end));
    }
    for i in 0..=wait {
        let start = 100 + i as u64 * 50;
        recorder.frame(Stages {
            start: at(start),
            acquired: at(start + 1),
            simulated: at(start + 2),
            drawn: at(start + 3),
            submitted: at(start + 4),
            end: at(start + 10 + i as u64 % 3),
            ticks: u8::from(i == wait),
        });
    }
    let log = recorder.finish(true);
    assert_eq!(
        parse(&serde_json::to_vec(&log).unwrap()).as_ref(),
        Some(&log)
    );
    log
}

fn reject_longer(mut log: Log, kind: Input, duration: u64) {
    let batch = match kind {
        Immediate => &mut log.frames[0].immediate,
        Tick => &mut log.frames.last_mut().unwrap().tick,
    };
    batch.as_mut().unwrap().handlers_ns = duration;
    assert!(parse(&serde_json::to_vec(&log).unwrap()).is_none());
}

#[test]
fn singleton_cannot_run_into_next_callback_even_if_the_sum_fits() {
    for (first, second) in [(Immediate, Tick), (Tick, Immediate)] {
        for wait in [0, 2] {
            let log = recorded(&[(first, 10, 20), (second, 20, 25)], wait);
            // 16 ns of total work fits before the frame starts at 100 ns,
            // but the first handler must have ended by the 20 ns dispatch.
            reject_longer(log, first, 11);
        }
    }
}

#[test]
fn zero_duration_callbacks_can_touch_but_cannot_interrupt_a_handler() {
    for (first, second) in [(Immediate, Tick), (Tick, Immediate)] {
        let tied = recorded(&[(first, 10, 10), (second, 10, 14)], 1);
        reject_longer(tied, first, 1);
        let boundary = recorded(&[(first, 10, 20), (second, 20, 20)], 1);
        reject_longer(boundary, first, 11);
    }
}

#[test]
fn singleton_must_respect_both_known_starts_of_an_interleaved_batch() {
    for (single, multiple) in [(Immediate, Tick), (Tick, Immediate)] {
        let log = recorded(&[(multiple, 5, 7), (single, 10, 20), (multiple, 20, 25)], 2);
        reject_longer(log, single, 11);
        let log = recorded(
            &[(single, 10, 20), (multiple, 20, 25), (multiple, 30, 32)],
            2,
        );
        reject_longer(log, single, 11);
    }
}

#[test]
fn earlier_handlers_must_fit_before_a_later_singleton() {
    for (single, multiple) in [(Immediate, Tick), (Tick, Immediate)] {
        for (last, end) in [(15, 20), (20, 25)] {
            let log = recorded(
                &[
                    (multiple, 10, last),
                    (multiple, last, 20),
                    (single, 20, end),
                ],
                2,
            );
            reject_longer(log, multiple, 11);
        }
        // A zero-length singleton may precede a coincident final handler.
        recorded(
            &[(multiple, 10, 20), (single, 20, 20), (multiple, 20, 25)],
            2,
        );
    }
}

#[test]
fn equal_starts_can_have_zero_length_handlers_and_tick_can_survive_eviction() {
    recorded(&[(Immediate, 10, 10), (Tick, 10, 10)], 0);
    let coalesced = recorded(
        &[(Immediate, 10, 10), (Tick, 10, 10), (Immediate, 10, 20)],
        0,
    );
    reject_longer(coalesced, Tick, 1);
    recorded(
        &[(Immediate, 10, 10), (Tick, 10, 20), (Immediate, 20, 25)],
        2,
    );
    let evicted = recorded(&[(Tick, 10, 20), (Immediate, 20, 25)], LIMIT);
    assert_eq!(evicted.evicted_frames, 1);
    assert!(evicted.frames.last().unwrap().tick.is_some());
}
