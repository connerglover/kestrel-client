//! Kestrel's own layer over a game: themed menus and options.
//! It knows nothing about the game beyond what the host hands over.
mod board;
mod find;
pub mod hud;
pub mod letters;
pub mod menu;
pub mod merge;
pub mod options;
pub mod pads;
pub mod style;

pub use hud::{Hud, Keys, Shown};
pub use menu::{Ask, Info, Menu, Request, Status};
pub use options::Options;
