//! Kestrel's interface engine. It has no built-in look or pages.
//! Themes supply all of that, and hosts supply data and actions.
pub mod clock;
pub mod flight;
pub mod gpu;
pub mod syntax;
mod text;
pub mod theme;
pub mod ui;
pub mod value;
pub mod words;

pub use syntax::Contract;
pub use theme::Theme;
pub use ui::{Command, Ui};
pub use value::Value;
pub use words::Words;
