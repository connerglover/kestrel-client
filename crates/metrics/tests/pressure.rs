//! Deterministic software clocks. Nothing here measures a physical device.
use kestrel_metrics::{Input, Recorder, Source, Stages, parse};
use std::time::{Duration, Instant};

fn frame(start: Instant, ticks: u8) -> Stages {
    let at = |us| start + Duration::from_micros(us);
    Stages {
        start,
        acquired: at(1),
        simulated: at(2),
        drawn: at(3),
        submitted: at(4),
        end: at(5),
        ticks,
    }
}

#[test]
fn pending_handlers_survive_eviction_until_the_first_simulation_tick() {
    let mut recorder = Recorder::new(Source::Window);
    let origin = Instant::now();
    // Each 100 us period contains 16 tick callbacks (1,2,3,4 us repeated),
    // then one 2 us immediate callback and a five-stage frame without a tick.
    let at = |us| origin + Duration::from_micros(us);
    for i in 0..4096 {
        let base = i * 100;
        for j in 0..16 {
            let t = base + j * 4;
            recorder.input(Input::Tick, at(t), at(t + 1 + j % 4));
        }
        recorder.input(Input::Immediate, at(base + 65), at(base + 67));
        recorder.frame(frame(at(base + 75), 0));
    }
    recorder.frame(frame(at(409_675), 3));
    recorder.frame(frame(at(409_775), 1));
    let log = recorder.finish(true);
    assert_eq!(log.total_frames, 4098);
    assert_eq!(log.invalid_frames, 0);
    assert_eq!(log.evicted_frames, 2098);
    assert_eq!(log.discarded_inputs, 0);
    assert_eq!(log.frames.len(), 2000);
    for (index, f) in log.frames.iter().enumerate() {
        assert_eq!(f.sequence, 2099 + index as u64);
        // Eviction cannot break cadence even at the retained front.
        assert_eq!(f.interval_ns, Some(100_000));
        if f.sequence <= 4096 {
            let batch = f.immediate.as_ref().unwrap();
            assert_eq!(batch.count, 1);
            assert_eq!(batch.handlers_ns, 2_000);
            assert_eq!(batch.first_to_submit_ns, 14_000);
            assert_eq!(batch.last_to_submit_ns, 14_000);
        } else {
            assert!(f.immediate.is_none());
        }
        if f.sequence == 4097 {
            let batch = f.tick.as_ref().unwrap();
            assert_eq!(batch.count, 65_536);
            assert_eq!(batch.handlers_ns, 4096 * 40_000);
            assert_eq!(batch.first_to_submit_ns, 409_679_000);
            assert_eq!(batch.last_to_submit_ns, 119_000);
        } else {
            assert!(f.tick.is_none());
        }
    }
    // A valid batch can start long before the first frame in the file.
    let bytes = serde_json::to_vec(&log).unwrap();
    let retained = parse(&bytes).expect("eviction must not invalidate an older tick batch");
    assert_eq!(retained.frames.len(), 2000);
}

#[test]
fn unrepresentable_durations_break_cadence_and_discard_pending_callbacks() {
    let start = Instant::now();
    let Some(late) = start.checked_add(Duration::from_secs(u64::MAX / 1_000_000_000 + 1)) else {
        // This platform cannot represent an instant that far in the future.
        return;
    };
    let us = Duration::from_micros(1);
    let middle = start + (late - start) / 2;
    let check = |mut recorder: Recorder, invalid: Stages, discarded: u64, cause: &str| {
        recorder.frame(invalid);
        recorder.frame(frame(late + 10 * us, 1));
        let log = recorder.finish(true);
        assert_eq!(log.invalid_frames, 1, "{cause}");
        assert_eq!(log.discarded_inputs, discarded, "{cause}");
        assert_eq!(log.frames.len() as u64, log.total_frames - 1, "{cause}");
        let recovered = log.frames.last().unwrap();
        assert_eq!(recovered.sequence, log.total_frames);
        assert_eq!(recovered.interval_ns, None, "{cause}");
        assert!(recovered.tick.is_none(), "{cause}");
        assert!(
            parse(&serde_json::to_vec(&log).unwrap()).is_some(),
            "{cause}"
        );
    };

    // No simulation tick here. The handler sum itself must be checked
    // before a pending batch is consumed and its total age is computed.
    let mut single = Recorder::new(Source::Window);
    single.input(Input::Tick, start, late);
    check(single, frame(late, 0), 1, "one handler");
    let mut sum = Recorder::new(Source::Window);
    sum.input(Input::Tick, start, middle);
    sum.input(Input::Tick, middle, late);
    check(sum, frame(late, 0), 2, "sum of handlers");

    let mut batch = Recorder::new(Source::Window);
    batch.input(Input::Tick, start, start + us);
    check(batch, frame(late, 1), 1, "batch age");
    let mut interval = Recorder::new(Source::Window);
    interval.frame(frame(start, 0));
    interval.input(Input::Tick, late, late + us);
    check(interval, frame(late + 2 * us, 1), 1, "frame interval");

    let mut stage = frame(late, 0);
    stage.start = start;
    check(Recorder::new(Source::Window), stage, 0, "single stage");
    let mut total = frame(late, 0);
    total.start = start;
    total.acquired = middle;
    check(Recorder::new(Source::Window), total, 0, "sum of stages");
}
