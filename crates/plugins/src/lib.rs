//! Client plugins. A plugin is one WebAssembly file that carries its own
//! description. It sees the parts of the game its description names, answers
//! with rows for the HUD, and can ask for changes from a fixed list. It can't
//! reach files, the network, the game's memory or the player's controls.
#![forbid(unsafe_code)]

pub mod about;
pub mod choices;
mod guest;
pub mod panel;
pub mod run;
pub mod sketch;

pub use about::{About, Kind, Screen, Setting, folder};
pub use choices::Choices;
pub use guest::Guest;
pub use kestrel_sdk::live;
pub use run::{Plugins, Row, Shown, Tint};

pub type Result<T> = std::result::Result<T, String>;
