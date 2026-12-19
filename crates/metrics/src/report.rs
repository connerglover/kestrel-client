//! Local summaries of validated host timestamps. All durations are elapsed
//! software time, including waits on the calling thread.
use crate::{Batch, Source, cadence, parse};
use std::fmt::Write;

fn millis(ns: u64) -> String {
    format!("{}.{:06}", ns / 1_000_000, ns % 1_000_000)
}

fn row(out: &mut String, label: &str, mut samples: Vec<u64>) -> Option<()> {
    write!(out, "{label} | {} samples | ", samples.len()).ok()?;
    if samples.is_empty() {
        return writeln!(out, "unavailable").ok();
    }
    samples.sort_unstable();
    let [p50, p95, p99] = [50, 95, 99].map(|p| {
        let rank = (samples.len() * p).div_ceil(100);
        millis(samples[rank - 1])
    });
    writeln!(out, "{p50} / {p95} / {p99}").ok()
}

#[derive(Default)]
struct Callbacks {
    count: u64,
    handlers: Vec<u64>,
    first: Vec<u64>,
    last: Vec<u64>,
}

impl Callbacks {
    fn record(&mut self, batch: &Batch) -> Option<()> {
        self.count = self.count.checked_add(batch.count)?;
        self.handlers.push(batch.handlers_ns);
        self.first.push(batch.first_to_submit_ns);
        self.last.push(batch.last_to_submit_ns);
        Some(())
    }

    fn summary(&mut self, out: &mut String, kind: &str) -> Option<()> {
        let frames = self.handlers.len();
        writeln!(
            out,
            "{kind} callbacks {} across {frames} frames. Additional callbacks grouped into those frames {}.",
            self.count,
            self.count.checked_sub(frames as u64)?
        )
        .ok()?;
        if frames != 0 {
            let (_, median, _) = self.last.select_nth_unstable((frames - 1) / 2);
            writeln!(
                out,
                "Median time from the last callback until submit returned was {} ms.",
                millis(*median)
            )
            .ok()?;
        }
        Some(())
    }

    fn rows(self, out: &mut String, kind: &str) -> Option<()> {
        row(
            out,
            &format!("{kind} handlers (sum per frame)"),
            self.handlers,
        )?;
        let kind = kind.to_ascii_lowercase();
        row(
            out,
            &format!("First {kind} input to submit return"),
            self.first,
        )?;
        row(
            out,
            &format!("Last {kind} input to submit return"),
            self.last,
        )
    }
}

/// Format a host log for the local timings command. Reject malformed logs
/// before calculating coverage or showing any timing claims.
pub fn report(bytes: &[u8]) -> Option<String> {
    let log = parse(bytes)?;
    let (source, finish) = match log.source {
        Source::Window => ("window", "Present return"),
        Source::Offscreen => ("offscreen", "Offscreen wait"),
    };
    let exit = if log.clean_exit {
        "clean"
    } else {
        "incomplete"
    };
    let retained = log.frames.len();
    let mut immediate = Callbacks::default();
    let mut tick = Callbacks::default();
    let mut first_wait = Vec::new();
    let mut last_wait = Vec::new();
    let mut after_entry = Vec::new();
    let labels = [
        "Acquire",
        "Simulation",
        "Draw",
        "Submit",
        finish,
        "Frame start to end",
    ];
    let mut stages = labels.map(|_| Vec::with_capacity(retained));
    let mut ticks = 0_u64;
    let mut tick_frames = 0;
    for frame in &log.frames {
        let work = frame
            .simulate_ns
            .checked_add(frame.draw_ns)?
            .checked_add(frame.submit_ns)?;
        let elapsed = frame
            .acquire_ns
            .checked_add(work)?
            .checked_add(frame.finish_ns)?;
        for (samples, duration) in stages.iter_mut().zip([
            frame.acquire_ns,
            frame.simulate_ns,
            frame.draw_ns,
            frame.submit_ns,
            frame.finish_ns,
            elapsed,
        ]) {
            samples.push(duration);
        }
        if frame.ticks > 0 {
            ticks += u64::from(frame.ticks);
            tick_frames += 1;
        }
        if let Some(batch) = &frame.immediate {
            immediate.record(batch)?;
        }
        if let Some(batch) = &frame.tick {
            tick.record(batch)?;
            // The first tick begins at acquisition return. Split each
            // batch before sorting, never subtract aggregate percentiles.
            first_wait.push(batch.first_to_submit_ns.checked_sub(work)?);
            last_wait.push(batch.last_to_submit_ns.checked_sub(work)?);
            after_entry.push(work);
        }
    }

    let mut out = format!(
        "Kestrel host CPU timings\nSource {source}. Exit {exit}. Retained frames {retained} of {}.\n",
        log.total_frames
    );
    if let (Some(first), Some(last)) = (log.frames.first(), log.frames.last()) {
        writeln!(
            out,
            "Frame numbers {} through {}. Simulation ran {ticks} ticks across {tick_frames} frames.",
            first.sequence, last.sequence
        ).ok()?;
    } else {
        out.push_str("No frames available for timing.\n");
    }
    writeln!(
        out,
        "Evicted frames {}. Invalid frames {}. Discarded inputs {}. Pauses {}.",
        log.evicted_frames, log.invalid_frames, log.discarded_inputs, log.pauses
    )
    .ok()?;
    if !log.clean_exit || retained as u64 != log.total_frames || log.discarded_inputs != 0 {
        out.push_str("This run has incomplete coverage.\n");
    }
    writeln!(out, "\n{}\n", cadence::describe(&log)).ok()?;
    immediate.summary(&mut out, "Immediate")?;
    tick.summary(&mut out, "Tick")?;
    out.push_str(
        "Immediate inputs are eligible on the next frame. Tick inputs wait for a frame with a simulation tick.\n\n\
         Developer timings for retained frames\n\
         Segment | samples | p50 / p95 / p99 (ms, nearest rank)\n",
    );
    for (label, samples) in labels.into_iter().zip(stages) {
        row(&mut out, label, samples)?;
    }
    immediate.rows(&mut out, "Immediate")?;
    tick.rows(&mut out, "Tick")?;
    row(&mut out, "First tick input to tick entry", first_wait)?;
    row(&mut out, "Last tick input to tick entry", last_wait)?;
    row(&mut out, "Tick entry to submit return", after_entry)?;
    out.push_str(
        "\nInput rows use one sample per frame containing that input class. \
         Tick entry is the start of the first simulation tick after acquisition.\n\
         Callback-to-submit times are software proxies. They include handler time and waits. \
         A callback can be recorded even when the frame shows no change.\n\
         These timestamps cannot measure physical input timing, GPU execution or input-to-display latency.\n",
    );
    Some(out)
}
