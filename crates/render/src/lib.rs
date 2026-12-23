//! Kestrel's renderer. A game describes its world: blocks, light levels, shapes,
//! the time of day and where the player looks. This crate makes the picture.
//! How it looks, camera included, comes from a shader pack.
pub mod camera;
mod card;
mod draw;
mod flow;
pub mod matter;
pub mod pack;
mod particles;
mod rays;
mod storm;

pub use camera::{Camera, Eye, Step, View};
pub use card::{RAYS, wants};
pub use draw::{
    Bolt, Cell, Extras, Fluid, Given, LIGHTS, Light, Mesh, Place, Renderer, Scene, Surface, Tiles,
    WORLD,
};
pub use pack::Pack;
pub use particles::{Birth, Event, Stuff, Wick};
pub use rays::{Id, Kind as Reached, Quad, Rays, Tracer};
