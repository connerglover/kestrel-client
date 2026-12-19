use crate::{Batch, Frame, Input, LIMIT, Log, SCHEMA, Source, Stages};
use std::{collections::VecDeque, time::Instant};

fn elapsed(start: Instant, end: Instant) -> Option<u64> {
    end.checked_duration_since(start)?
        .as_nanos()
        .try_into()
        .ok()
}

struct Pending {
    first: Instant,
    last: Instant,
    count: u64,
    handlers_ns: u64,
}

impl Pending {
    fn batch(&self, s: &Stages) -> Option<Batch> {
        // The total span, including the final stage, must fit the log too.
        elapsed(self.first, s.end)?;
        Some(Batch {
            count: self.count,
            handlers_ns: self.handlers_ns,
            first_to_submit_ns: elapsed(self.first, s.submitted)?,
            last_to_submit_ns: elapsed(self.last, s.submitted)?,
        })
    }
}

/// Bounded software timing for one serial host loop. Only durations and
/// counts leave the recorder. A submission does not establish display time.
pub struct Recorder {
    source: Source,
    frames: VecDeque<Frame>,
    total_frames: u64,
    invalid_frames: u64,
    discarded_inputs: u64,
    pauses: u64,
    previous_end: Option<Instant>,
    // End of the preceding frame or, if later, the most recent callback.
    available: Option<Instant>,
    invalid_input: bool,
    immediate: Option<Pending>,
    tick: Option<Pending>,
}

impl Recorder {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            frames: VecDeque::with_capacity(LIMIT),
            total_frames: 0,
            invalid_frames: 0,
            discarded_inputs: 0,
            pauses: 0,
            previous_end: None,
            available: None,
            invalid_input: false,
            immediate: None,
            tick: None,
        }
    }

    /// Coalesce without retaining individual callback times or payloads.
    pub fn input(&mut self, kind: Input, start: Instant, end: Instant) {
        let pending = match kind {
            Input::Immediate => &mut self.immediate,
            Input::Tick => &mut self.tick,
        }
        .get_or_insert(Pending {
            first: start,
            last: start,
            count: 0,
            handlers_ns: 0,
        });
        // Count malformed callbacks too, so discarding a segment accounts
        // for every input, including later arrivals before the next frame.
        pending.count += 1;
        pending.last = start;
        if self.available.is_some_and(|t| start < t) {
            self.invalid_input = true;
        }
        self.available = Some(end);
        match elapsed(start, end).and_then(|ns| pending.handlers_ns.checked_add(ns)) {
            Some(sum) => pending.handlers_ns = sum,
            None => self.invalid_input = true,
        }
    }

    fn break_cadence(&mut self) {
        for batch in [self.immediate.take(), self.tick.take()]
            .into_iter()
            .flatten()
        {
            self.discarded_inputs += batch.count;
        }
        self.previous_end = None;
        self.available = None;
        self.invalid_input = false;
    }

    /// Repeated pauses without an intervening valid frame count only once.
    pub fn pause(&mut self) {
        if self.previous_end.is_some() {
            self.pauses += 1;
        }
        self.break_cadence();
    }

    pub fn frame(&mut self, s: Stages) {
        self.total_frames += 1;
        let Some(frame) = self.measure(&s) else {
            self.invalid_frames += 1;
            self.break_cadence();
            return;
        };
        self.previous_end = Some(s.end);
        self.available = Some(s.end);
        self.immediate = None;
        if s.ticks > 0 {
            self.tick = None;
        }
        if self.frames.len() == LIMIT {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    // Validate everything before consuming either batch. A bad timestamp
    // invalidates the entire frame, including inputs waiting for a tick.
    fn measure(&self, s: &Stages) -> Option<Frame> {
        if self.invalid_input || s.ticks > 10 || self.available.is_some_and(|t| s.start < t) {
            return None;
        }
        elapsed(s.start, s.end)?;
        let interval_ns = match self.previous_end {
            Some(end) if s.end <= end => return None,
            Some(end) => Some(elapsed(end, s.end)?),
            None => None,
        };
        Some(Frame {
            sequence: self.total_frames,
            interval_ns,
            acquire_ns: elapsed(s.start, s.acquired)?,
            simulate_ns: elapsed(s.acquired, s.simulated)?,
            draw_ns: elapsed(s.simulated, s.drawn)?,
            submit_ns: elapsed(s.drawn, s.submitted)?,
            finish_ns: elapsed(s.submitted, s.end)?,
            ticks: s.ticks,
            immediate: match &self.immediate {
                Some(pending) => Some(pending.batch(s)?),
                None => None,
            },
            tick: match &self.tick {
                Some(pending) if s.ticks > 0 => Some(pending.batch(s)?),
                _ => None,
            },
        })
    }

    pub fn finish(mut self, clean_exit: bool) -> Log {
        self.break_cadence();
        Log {
            schema: SCHEMA.into(),
            source: self.source,
            clean_exit,
            total_frames: self.total_frames,
            invalid_frames: self.invalid_frames,
            evicted_frames: self.total_frames - self.invalid_frames - self.frames.len() as u64,
            discarded_inputs: self.discarded_inputs,
            pauses: self.pauses,
            frames: self.frames.into(),
        }
    }
}
