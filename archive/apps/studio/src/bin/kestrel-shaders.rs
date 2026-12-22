//! Standalone offline author preview, separate from Studio startup.
#![forbid(unsafe_code)]

#[path = "../../examples/gallery.rs"]
mod gallery;

fn main() -> std::process::ExitCode {
    match gallery::main() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
