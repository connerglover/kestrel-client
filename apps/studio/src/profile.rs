//! Opt-in CPU timings for the standalone window. A callback before a submission
//! does not establish that the input changed the display or when pixels appeared.
use kestrel_scene::pacing::{FramePacing, PacingSummary};
use std::{
    collections::VecDeque,
    io::{self, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

// Match the scene tracker's maximum window. Keep the raw samples in order so
// a reader can reproduce the summary and see gaps in presentation numbers.
const LIMIT: usize = 2_000;

pub struct FrameLog {
    path: PathBuf,
    last: Option<Instant>,
    presents: u64,
    pauses: u64,
    invalid: u64,
    evicted: u64,
    intervals: VecDeque<(u64, Duration)>,
    cpu: Option<CpuLog>,
}

/// The event loop is serial. Collapse callbacks between successful frames
/// into a constant-size record, even during high-polling input or a stall.
#[derive(Default)]
struct Inputs {
    count: u64,
    bounds: Option<(Instant, Instant, Instant)>, // first start, last start, last end
    handlers: Duration,
    invalid: bool,
}

pub(crate) struct Stages {
    pub start: Instant,
    pub acquired: Instant,
    pub drawn: Instant,
    pub submitted: Instant,
}

struct Sample {
    present: u64,
    stages: [Duration; 4],
    inputs: u64,
    handlers: Duration,
    to_submit: Option<(Duration, Duration)>,
}

struct CpuLog {
    pending: Inputs,
    discarded: u64,
    invalid: u64,
    evicted: u64,
    frames: VecDeque<Sample>,
}

impl CpuLog {
    fn record(&mut self, present: u64, previous: Option<Instant>, s: Stages, end: Instant) {
        let input = std::mem::take(&mut self.pending);
        let first = input.bounds.map_or(s.start, |b| b.0);
        if input.invalid
            || previous.is_some_and(|p| p > first || p >= end)
            || input.bounds.is_some_and(|b| b.2 > s.start)
            || s.start > s.acquired
            || s.acquired > s.drawn
            || s.drawn > s.submitted
            || s.submitted > end
        {
            self.invalid += 1;
            self.discarded += input.count;
            return;
        }
        if self.frames.len() == LIMIT {
            self.frames.pop_front();
            self.evicted += 1;
        }
        self.frames.push_back(Sample {
            present,
            stages: [
                s.acquired - s.start,
                s.drawn - s.acquired,
                s.submitted - s.drawn,
                end - s.submitted,
            ],
            inputs: input.count,
            handlers: input.handlers,
            to_submit: input
                .bounds
                .map(|(first, last, _)| (s.submitted - first, s.submitted - last)),
        });
    }

    fn write(&self, out: &mut Vec<u8>) -> io::Result<()> {
        write!(
            out,
            r#"
  "evicted_frames": {},
  "discarded_inputs": {},
  "invalid_frames": {},
  "frames": ["#,
            self.evicted,
            self.discarded + self.pending.count,
            self.invalid
        )?;
        for (i, frame) in self.frames.iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            let [acquire, draw, submit, present] = frame.stages.map(|d| d.as_nanos());
            let ns = |d: Duration| d.as_nanos().to_string();
            let first = frame.to_submit.map_or_else(|| "null".into(), |v| ns(v.0));
            let last = frame.to_submit.map_or_else(|| "null".into(), |v| ns(v.1));
            write!(
                out,
                r#"
    {{"present": {}, "acquire_ns": {acquire}, "draw_ns": {draw}, "submit_ns": {submit}, "present_ns": {present}, "inputs": {}, "handlers_ns": {}, "first_input_to_submit_ns": {first}, "last_input_to_submit_ns": {last}}}"#,
                frame.present,
                frame.inputs,
                frame.handlers.as_nanos()
            )?;
        }
        out.extend_from_slice(b"\n  ],");
        Ok(())
    }
}

impl FrameLog {
    /// Preflight only. The selected file is created once, on event-loop exit.
    pub fn new(path: PathBuf) -> kestrel_store::Result<Self> {
        kestrel_store::check_new_file(&path)?;
        Ok(Self {
            path,
            last: None,
            presents: 0,
            pauses: 0,
            invalid: 0,
            evicted: 0,
            intervals: VecDeque::with_capacity(LIMIT),
            cpu: None,
        })
    }

    /// Adds local interaction and rendering diagnostics to the pacing report.
    pub fn with_cpu(path: PathBuf) -> kestrel_store::Result<Self> {
        let mut log = Self::new(path)?;
        log.cpu = Some(CpuLog {
            pending: Inputs::default(),
            discarded: 0,
            invalid: 0,
            evicted: 0,
            frames: VecDeque::with_capacity(LIMIT),
        });
        Ok(log)
    }

    pub(crate) fn tracks_cpu(&self) -> bool {
        self.cpu.is_some()
    }

    pub(crate) fn input(&mut self, start: Instant, end: Instant) {
        if let Some(cpu) = &mut self.cpu {
            let input = &mut cpu.pending;
            input.count += 1;
            input.invalid |= start > end || input.bounds.is_some_and(|b| b.2 > start);
            let first = input.bounds.map_or(start, |b| b.0);
            input.bounds = Some((first, start, end));
            input.handlers += end.saturating_duration_since(start);
        }
    }

    pub(crate) fn discard_inputs(&mut self) {
        if let Some(cpu) = &mut self.cpu {
            cpu.discarded += std::mem::take(&mut cpu.pending).count;
        }
    }

    pub(crate) fn pause(&mut self) {
        self.discard_inputs();
        if self.last.take().is_some() {
            self.pauses += 1;
        }
    }

    pub(crate) fn finish_frame(&mut self, stages: Option<Stages>, at: Instant) {
        if let (Some(cpu), Some(stages)) = (&mut self.cpu, stages) {
            cpu.record(self.presents + 1, self.last, stages, at);
        }
        self.presented(at);
    }

    fn presented(&mut self, at: Instant) {
        self.presents += 1;
        let Some(previous) = self.last.replace(at) else {
            return;
        };
        if at <= previous {
            // Reject this boundary on both sides. Otherwise a clock regression
            // could manufacture a stall, or merge two intervals into one.
            self.invalid += 1;
            self.last = None;
            return;
        }
        if self.intervals.len() == LIMIT {
            self.intervals.pop_front();
            self.evicted += 1;
        }
        self.intervals.push_back((self.presents, at - previous));
    }

    pub(crate) fn finish(self, clean_exit: bool) -> kestrel_store::Result<()> {
        kestrel_store::write_new_file(&self.path, &self.report(clean_exit)?)
    }

    // No formatting, sorting, or file I/O on the render path. Only fixed labels,
    // numbers, booleans and null enter this schema. Never serialize the path.
    fn report(&self, clean_exit: bool) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let schema = if self.cpu.is_some() {
            "kestrel.studio.cpu.v1"
        } else {
            "kestrel.studio.present.v1"
        };
        write!(
            out,
            r#"{{
  "schema": "{schema}",
  "measurement": "cpu_application_present_return",
  "clean_exit": {clean_exit},
  "total_presents": {},
  "pauses": {},
  "invalid_timestamps": {},
  "evicted_intervals": {},
  "intervals": ["#,
            self.presents, self.pauses, self.invalid, self.evicted
        )?;

        // Replay just the retained durations on a gap-free timeline, so
        // inactive periods contribute neither a sample nor elapsed time.
        let mut pacing = FramePacing::default();
        let mut elapsed = Duration::ZERO;
        let _ = pacing.record(elapsed);
        for (i, &(present, interval)) in self.intervals.iter().enumerate() {
            elapsed = elapsed
                .checked_add(interval)
                .ok_or(io::ErrorKind::InvalidData)?;
            if !pacing.record(elapsed) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if i != 0 {
                out.push(b',');
            }
            write!(
                out,
                "\n    {{\"present\": {present}, \"interval_ns\": {}}}",
                interval.as_nanos()
            )?;
        }
        out.extend_from_slice(b"\n  ],");
        if let Some(cpu) = &self.cpu {
            cpu.write(&mut out)?;
        }
        write!(out, "\n  \"summary\": ")?;
        if let Some(summary) = pacing.summary() {
            if summary.intervals != self.intervals.len() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            write_summary(&mut out, summary)?;
        } else {
            out.extend_from_slice(b"null");
        }
        out.extend_from_slice(b"\n}\n");
        Ok(out)
    }
}

fn write_summary(out: &mut Vec<u8>, s: PacingSummary) -> io::Result<()> {
    let rate = |fps: Option<f64>| fps.map_or_else(|| "null".to_string(), |v| v.to_string());
    write!(
        out,
        r#"{{
    "intervals": {},
    "elapsed_ns": {},
    "average_fps": {},
    "p50_ns": {},
    "p95_ns": {},
    "p99_ns": {},
    "low_1_percent_fps": {},
    "low_0_1_percent_fps": {},
    "stalls_over_50_ms": {}
  }}"#,
        s.intervals,
        s.elapsed.as_nanos(),
        s.average_fps,
        s.p50.as_nanos(),
        s.p95.as_nanos(),
        s.p99.as_nanos(),
        rate(s.low_1_percent_fps),
        rate(s.low_0_1_percent_fps),
        s.stalls_over_50_ms
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn json(log: &FrameLog) -> String {
        String::from_utf8(log.report(true).unwrap()).unwrap()
    }

    fn frame(log: &mut FrameLog, start: Instant) {
        let t = |us| start + Duration::from_micros(us);
        log.finish_frame(
            Some(Stages {
                start,
                acquired: t(50),
                drawn: t(60),
                submitted: t(80),
            }),
            t(120),
        );
    }

    #[test]
    fn cpu_report_uses_callback_bounds_and_only_publishes_on_exit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private-name.json");
        let mut log = FrameLog::with_cpu(path.clone()).unwrap();
        let start = Instant::now();
        let t = |us| start + Duration::from_micros(us);
        log.input(t(0), t(10));
        log.input(t(20), t(25));
        frame(&mut log, t(30));
        frame(&mut log, t(200));
        assert!(!path.exists());
        log.finish(true).unwrap();
        let bytes = fs::read_to_string(path).unwrap();
        assert!(!bytes.contains("private-name"));
        let report: serde_json::Value = serde_json::from_str(&bytes).unwrap();
        assert_eq!(report["schema"], "kestrel.studio.cpu.v1");
        assert_eq!(report["intervals"][0]["interval_ns"], 170000);
        assert_eq!(
            report["frames"][0],
            serde_json::json!({
                "present": 1, "acquire_ns": 50000, "draw_ns": 10000,
                "submit_ns": 20000, "present_ns": 40000,
                "inputs": 2, "handlers_ns": 15000,
                "first_input_to_submit_ns": 110000, "last_input_to_submit_ns": 90000
            })
        );
        let idle = &report["frames"][1];
        assert_eq!(idle["inputs"], 0);
        assert_eq!(idle["handlers_ns"], 0);
        assert!(idle["first_input_to_submit_ns"].is_null());
        assert!(idle["last_input_to_submit_ns"].is_null());
    }

    #[test]
    fn invalid_stamps_focus_and_exit_do_not_attribute_stale_callbacks() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = FrameLog::with_cpu(dir.path().join("samples")).unwrap();
        let start = Instant::now();
        let t = |ms| start + Duration::from_millis(ms);
        log.input(t(0), t(1));
        log.pause();
        log.input(t(2), t(3));
        log.discard_inputs();
        frame(&mut log, t(4));
        log.input(t(5), t(4));
        frame(&mut log, t(6));
        log.input(t(7), t(9));
        frame(&mut log, t(8));
        log.finish_frame(
            Some(Stages {
                start: t(10),
                acquired: t(11),
                drawn: t(10),
                submitted: t(12),
            }),
            t(13),
        );
        frame(&mut log, t(14));
        log.input(t(15), t(16));
        let report: serde_json::Value =
            serde_json::from_slice(&log.report(false).unwrap()).unwrap();
        assert_eq!(report["clean_exit"], false);
        assert_eq!(report["discarded_inputs"], 5);
        assert_eq!(report["invalid_frames"], 3);
        assert_eq!(report["frames"].as_array().unwrap().len(), 2);
        assert_eq!(report["frames"][0]["inputs"], 0);
        assert_eq!(report["frames"][1]["inputs"], 0);
        assert_eq!(report["frames"][1]["present"], 5);
    }

    #[test]
    fn cpu_samples_are_bounded_independently_from_pacing() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = FrameLog::with_cpu(dir.path().join("samples")).unwrap();
        let capacity = log.cpu.as_ref().unwrap().frames.capacity();
        let start = Instant::now();
        for _ in 0..8000 {
            log.input(start, start);
        }
        frame(&mut log, start);
        assert_eq!(log.cpu.as_ref().unwrap().frames[0].inputs, 8000);
        for i in 1..=LIMIT {
            frame(&mut log, start + Duration::from_millis(i as u64));
        }
        assert_eq!(log.cpu.as_ref().unwrap().frames.capacity(), capacity);
        let report: serde_json::Value = serde_json::from_str(&json(&log)).unwrap();
        assert_eq!(report["evicted_frames"], 1);
        assert_eq!(report["evicted_intervals"], 0);
        assert_eq!(report["frames"].as_array().unwrap().len(), LIMIT);
        assert_eq!(report["frames"][0]["present"], 2);
    }

    #[test]
    fn empty_and_single_present_do_not_fabricate_metrics() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = FrameLog::new(dir.path().join("log")).unwrap();
        assert!(json(&log).contains("\"summary\": null"));
        log.presented(Instant::now());
        assert!(json(&log).contains("\"summary\": null"));
        assert!(!log.path.exists());
    }

    #[test]
    fn gaps_and_invalid_timestamps_never_form_intervals_or_leak_paths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private-name.json");
        let mut log = FrameLog::new(path.clone()).unwrap();
        let start = Instant::now();
        log.presented(start);
        log.presented(start + Duration::from_millis(10));
        log.pause();
        log.pause();
        for ms in [200, 200, 210, 209, 220, 250] {
            log.presented(start + Duration::from_millis(ms));
        }
        log.finish(false).unwrap();
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            r#"{
  "schema": "kestrel.studio.present.v1",
  "measurement": "cpu_application_present_return",
  "clean_exit": false,
  "total_presents": 8,
  "pauses": 1,
  "invalid_timestamps": 2,
  "evicted_intervals": 0,
  "intervals": [
    {"present": 2, "interval_ns": 10000000},
    {"present": 8, "interval_ns": 30000000}
  ],
  "summary": {
    "intervals": 2,
    "elapsed_ns": 40000000,
    "average_fps": 50,
    "p50_ns": 10000000,
    "p95_ns": 30000000,
    "p99_ns": 30000000,
    "low_1_percent_fps": null,
    "low_0_1_percent_fps": null,
    "stalls_over_50_ms": 0
  }
}
"#
        );
    }

    #[test]
    fn retained_frame_percentiles_and_lows_follow_scene_protocol() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = FrameLog::new(dir.path().join("log")).unwrap();
        let mut at = Instant::now();
        log.presented(at);
        for (count, ms) in [(500, 10), (450, 20), (40, 25), (8, 50), (1, 100), (1, 500)] {
            for _ in 0..count {
                at += Duration::from_millis(ms);
                log.presented(at);
            }
            if ms == 100 {
                assert!(json(&log).contains("\"low_0_1_percent_fps\": null"));
            }
        }
        let report = json(&log);
        assert!(report.contains("\"average_fps\": 62.5,"));
        assert!(report.contains("\"p50_ns\": 10000000,"));
        assert!(report.contains("\"p95_ns\": 20000000,"));
        assert!(report.contains("\"p99_ns\": 25000000,"));
        assert!(report.contains("\"low_1_percent_fps\": 10,"));
        assert!(report.contains("\"low_0_1_percent_fps\": 2,"));
        assert!(report.contains("\"stalls_over_50_ms\": 2\n"));
    }

    #[test]
    fn bounded_log_evicts_old_samples_from_both_raw_data_and_statistics() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = FrameLog::new(dir.path().join("log")).unwrap();
        let capacity = log.intervals.capacity();
        let start = Instant::now();
        log.presented(start);
        for i in 0..=4_000 {
            log.presented(start + Duration::from_millis(500 + i * 5));
        }
        assert_eq!(log.intervals.capacity(), capacity);
        let report = json(&log);
        assert!(report.len() < 192 * 1024);
        assert_eq!(report.matches("\"interval_ns\"").count(), 2_000);
        assert!(report.contains("\"evicted_intervals\": 2001,"));
        assert!(report.contains("\"present\": 2003,"));
        assert!(report.contains("\"present\": 4002,"));
        assert!(report.contains("\"average_fps\": 200,"));
        assert!(report.contains("\"stalls_over_50_ms\": 0\n"));
    }

    #[test]
    fn destination_created_during_session_is_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        let log = FrameLog::new(path.clone()).unwrap();
        fs::write(&path, b"original").unwrap();
        assert!(log.finish(true).is_err());
        assert!(FrameLog::new(path.clone()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"original");
    }
}
