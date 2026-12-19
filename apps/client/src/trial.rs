//! Historical trial record schema. The observer cannot generate trials.
use kestrel_protocol::pose::Pose;
/// Client evidence only. The final local pose cannot establish server acceptance.
#[derive(Debug, PartialEq)]
pub struct Report {
    pub dimension: i32,
    pub mode: u8,
    /// First position correction after Join Game, before trial input.
    pub spawn: Pose,
    /// Forward samples, independent of terrain clearance and transport progress.
    pub held_ticks: u32,
    /// Translated poses committed after a successful flush.
    pub steps: u32,
    /// Forward was released and a subsequent stationary sample flushed.
    pub released: bool,
    /// Corrections after the first, including before the first input.
    pub corrections: u32,
    pub final_feet: [f64; 3],
}
