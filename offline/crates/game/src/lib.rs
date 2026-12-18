#![forbid(unsafe_code)]
//! Local headless checks for the owner-supplied 1.8.9 reference.
pub mod camera;
pub mod clock;
pub mod collision;
pub mod faces;
pub mod flat;
pub mod input;
pub mod look;
pub mod motion;
pub mod ray;
mod simulation;
pub mod texture;
pub mod trig;
pub use simulation::{Action, Simulation};
