//! Opt-in local diagnostics for the standalone window. Only CPU-side application
//! present returns are timed. Display changes, GPU work and input latency are unknown.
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
        })
    }

    pub(crate) fn pause(&mut self) {
        if self.last.take().is_some() {
            self.pauses += 1;
        }
    }

    pub(crate) fn presented(&mut self, at: Instant) {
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
        write!(
            out,
            r#"{{
  "schema": "kestrel.studio.present.v1",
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
        write!(out, "\n  ],\n  \"summary\": ")?;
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
