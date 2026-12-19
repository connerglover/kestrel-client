//! Synthetic host timestamps for focus gaps, shutdown and fresh recordings.
use kestrel_metrics::{Input, Recorder, Source, Stages};
use std::time::{Duration, Instant};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn frame(start: Instant, ticks: u8) -> Stages {
    Stages {
        start,
        acquired: start + ms(1),
        simulated: start + ms(2),
        drawn: start + ms(3),
        submitted: start + ms(4),
        end: start + ms(5),
        ticks,
    }
}

#[test]
fn losing_focus_discards_pending_callbacks_and_excludes_the_gap_from_cadence() {
    let mut rec = Recorder::new(Source::Window);
    let t = Instant::now();
    rec.input(Input::Tick, t, t + ms(1));
    rec.input(Input::Immediate, t + ms(2), t + ms(3));
    rec.frame(frame(t + ms(5), 0));
    rec.frame(frame(t + ms(21), 0));
    rec.input(Input::Immediate, t + ms(27), t + ms(28));
    rec.input(Input::Tick, t + ms(29), t + ms(30));
    rec.pause();

    let resumed = t + Duration::from_secs(120);
    rec.input(Input::Tick, resumed, resumed + ms(1));
    rec.frame(frame(resumed + ms(3), 1));
    rec.frame(frame(resumed + ms(23), 1));
    let bytes = serde_json::to_vec(&rec.finish(true)).unwrap();
    let log = kestrel_metrics::parse(&bytes).expect("recording with a focus gap");
    assert_eq!(log.pauses, 1);
    // Two deferred tick callbacks and one as-yet unpresented immediate callback.
    assert_eq!(log.discarded_inputs, 3);
    assert_eq!((log.total_frames, log.invalid_frames), (4, 0));
    let [first, second, third, fourth] = log.frames.as_slice() else {
        panic!("expected two frames on either side of the focus gap");
    };
    assert_eq!(first.interval_ns, None);
    assert_eq!(first.immediate.as_ref().unwrap().count, 1);
    assert!(first.tick.is_none() && second.tick.is_none());
    assert_eq!(second.interval_ns, Some(16_000_000));
    assert_eq!(third.sequence, 3);
    assert_eq!(third.interval_ns, None);
    assert!(third.immediate.is_none());
    let tick = third.tick.as_ref().unwrap();
    assert_eq!((tick.count, tick.handlers_ns), (1, 1_000_000));
    assert_eq!(tick.first_to_submit_ns, 7_000_000);
    assert_eq!(tick.last_to_submit_ns, 7_000_000);
    assert_eq!(fourth.interval_ns, Some(20_000_000));
    assert!(fourth.immediate.is_none() && fourth.tick.is_none());
}

#[test]
fn only_a_pause_that_ends_an_active_segment_counts() {
    let mut rec = Recorder::new(Source::Window);
    let t = Instant::now();
    rec.input(Input::Immediate, t, t + ms(1));
    rec.pause();
    rec.pause();
    rec.frame(frame(t + ms(2), 1));
    rec.pause();
    rec.input(Input::Tick, t + ms(8), t + ms(9));
    rec.pause();
    rec.frame(frame(t + ms(10), 1));
    rec.frame(frame(t + ms(20), 11)); // Invalid tick count already broke cadence.
    rec.pause();
    rec.frame(frame(t + ms(30), 1));
    rec.pause();
    rec.pause();
    let log = rec.finish(true);
    assert_eq!(log.pauses, 2);
    assert_eq!(log.discarded_inputs, 2);
    assert_eq!((log.total_frames, log.invalid_frames), (4, 1));
    assert_eq!(log.frames.len(), 3);
    assert_eq!(log.frames[2].sequence, 4);
    for f in log.frames {
        assert!(f.interval_ns.is_none());
        assert!(f.immediate.is_none() && f.tick.is_none());
    }
}

#[test]
fn finishing_counts_each_unconsumed_callback_without_inventing_a_frame() {
    for clean in [false, true] {
        let mut rec = Recorder::new(Source::Window);
        let t = Instant::now();
        rec.input(Input::Tick, t, t + ms(1));
        rec.frame(frame(t + ms(2), 0));
        rec.input(Input::Immediate, t + ms(8), t + ms(9));
        rec.input(Input::Immediate, t + ms(10), t + ms(11));
        let log = rec.finish(clean);
        assert_eq!(log.clean_exit, clean);
        assert_eq!(log.discarded_inputs, 3);
        assert_eq!(
            (log.total_frames, log.invalid_frames, log.pauses),
            (1, 0, 0)
        );
        assert_eq!(log.frames.len(), 1);
        assert!(log.frames[0].immediate.is_none() && log.frames[0].tick.is_none());
    }
}

#[test]
fn a_clean_restart_has_its_own_source_sequence_and_exit_label() {
    let mut first = Recorder::new(Source::Window);
    let t = Instant::now();
    first.frame(frame(t, 1));
    first.input(Input::Tick, t + ms(6), t + ms(7));
    first.pause();
    let interrupted = serde_json::to_value(first.finish(false)).unwrap();
    assert_eq!(interrupted["source"], "window");
    assert_eq!(interrupted["clean_exit"].as_bool(), Some(false));
    assert_eq!(interrupted["discarded_inputs"], 1);

    let mut next = Recorder::new(Source::Offscreen);
    next.frame(frame(t + ms(12), 0));
    let bytes = serde_json::to_vec(&next.finish(true)).unwrap();
    let log = kestrel_metrics::parse(&bytes).expect("fresh offscreen recording");
    let encoded = serde_json::to_value(&log).unwrap();
    assert_eq!(encoded["source"], "offscreen");
    assert!(log.clean_exit);
    assert_eq!((log.pauses, log.discarded_inputs), (0, 0));
    assert_eq!(log.frames[0].sequence, 1);
    assert_eq!(log.frames[0].interval_ns, None);
}
