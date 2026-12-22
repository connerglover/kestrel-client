//! Kestrel's own layer over a game: themed menus and options.
//! It knows nothing about the game beyond what the host hands over.
pub mod menu;
pub mod options;

pub use menu::{Ask, Info, Menu, Status};
pub use options::Options;
