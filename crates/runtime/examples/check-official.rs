//! Run after tools/build-plugins.ps1 with the build directory as argument.
use kestrel_runtime::{Capability, Display, Frame, Plugin};
use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let directory = PathBuf::from(
        env::args_os()
            .nth(1)
            .ok_or("expected plugin output directory")?,
    );
    let mut fps = Plugin::load(&fs::read(directory.join("fps.wasm"))?, Capability::Fps)?;
    let mut keys = Plugin::load(
        &fs::read(directory.join("keystrokes.wasm"))?,
        Capability::Keys,
    )?;
    for value in 0..=u16::MAX {
        let frame = Frame {
            fps: value,
            actions: value as u8,
            focused: value & 256 != 0,
        };
        assert_eq!(fps.update(frame)?, Display::Fps(value));
        assert_eq!(
            keys.update(frame)?,
            Display::Keys(if frame.focused { frame.actions & 31 } else { 0 })
        );
    }
    println!("Both official guests passed 65,536 samples each.");
    Ok(())
}
