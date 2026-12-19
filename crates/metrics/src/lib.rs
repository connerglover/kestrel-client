//! Local, opt-in software timing for serial native event loops.
//! A tick marks eligibility to consume an input. It does not establish
//! that the input changed the frame or when any pixels became visible.
#![forbid(unsafe_code)]

mod cadence;
mod export;
mod recorder;
mod report;
mod validate;

use serde::{Deserialize, Deserializer, Serialize};
use std::time::Instant;

pub use export::write_new;
pub use recorder::Recorder;
pub use report::report;
pub use validate::parse;

pub const LIMIT: usize = 2000;
pub const SCHEMA: &str = "kestrel.host.cpu.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Window,
    Offscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Immediate,
    Tick,
}

#[derive(Debug, Clone, Copy)]
pub struct Stages {
    pub start: Instant,
    pub acquired: Instant,
    pub simulated: Instant,
    pub drawn: Instant,
    pub submitted: Instant,
    pub end: Instant,
    pub ticks: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Log {
    pub schema: String,
    #[serde(deserialize_with = "source")]
    pub source: Source,
    pub clean_exit: bool,
    pub total_frames: u64,
    pub invalid_frames: u64,
    pub evicted_frames: u64,
    pub discarded_inputs: u64,
    pub pauses: u64,
    #[serde(deserialize_with = "validate::frames")]
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub sequence: u64,
    #[serde(deserialize_with = "required_interval")]
    pub interval_ns: Option<u64>,
    pub acquire_ns: u64,
    pub simulate_ns: u64,
    pub draw_ns: u64,
    pub submit_ns: u64,
    pub finish_ns: u64,
    pub ticks: u8,
    #[serde(deserialize_with = "validate::batch")]
    pub immediate: Option<Batch>,
    #[serde(deserialize_with = "validate::batch")]
    pub tick: Option<Batch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub count: u64,
    pub handlers_ns: u64,
    pub first_to_submit_ns: u64,
    pub last_to_submit_ns: u64,
}

// A missing key must not be confused with an explicitly absent interval.
fn required_interval<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Option::<u64>::deserialize(d)
}
fn source<'de, D: Deserializer<'de>>(d: D) -> Result<Source, D::Error> {
    match String::deserialize(d)?.as_str() {
        "window" => Ok(Source::Window),
        "offscreen" => Ok(Source::Offscreen),
        _ => Err(serde::de::Error::custom("invalid source")),
    }
}
