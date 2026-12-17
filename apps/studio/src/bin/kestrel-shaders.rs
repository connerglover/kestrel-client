//! Standalone offline author preview, separate from Studio startup.
#![forbid(unsafe_code)]

#[path = "../../examples/gallery.rs"]
mod gallery;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    gallery::main()
}
