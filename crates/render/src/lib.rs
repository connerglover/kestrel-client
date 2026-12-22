//! Kestrel's renderer. A game describes its world: blocks, light levels, shapes,
//! the time of day and where the player looks. This crate makes the picture.
//! How it looks, camera included, comes from a shader pack.
pub mod camera;
mod draw;
pub mod pack;

pub use camera::{Camera, Eye, Step, View};
pub use draw::{Cell, Extras, Fluid, Given, Mesh, Place, Renderer, Scene, Surface, Tiles, WORLD};
pub use pack::Pack;
