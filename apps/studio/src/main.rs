use kestrel_studio::{Studio, capture, paint::Canvas, window};
use std::{error::Error, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = std::env::current_exe()?
        .parent()
        .ok_or("Missing install directory")?
        .to_path_buf();
    let mut data = root.join("data");
    let mut guests = root.join("plugins");
    let mut shot = None;
    let mut bitmap = None;
    let mut size = [1320, 790];
    while let Some(arg) = args.next() {
        match arg.to_str(){
            Some("--hud-font")=>bitmap=Some(PathBuf::from(args.next().ok_or("Expected a local bitmap font PNG")?)),
            Some("--data")=>data=PathBuf::from(args.next().ok_or("Expected local data directory")?),
            Some("--plugins")=>guests=PathBuf::from(args.next().ok_or("Expected trusted plugin directory")?),
            Some("--capture")=>shot=Some(PathBuf::from(args.next().ok_or("Expected PNG path")?)),
            Some("--compact")=>size=[900,640],
            _=>return Err("Usage: kestrel-studio [--data DIR] [--plugins DIR] [--hud-font FILE.png] [--capture NEW.png] [--compact]".into()),
        }
    }
    let mut studio = Studio::open(&data, &guests)?;
    if let Some(path) = bitmap {
        let bytes = kestrel_store::read_bitmap_font(&path)?;
        let font = kestrel_studio::bitmap::BitmapFont::decode(&bytes)?;
        studio.set_hud_font(Some(font));
    }
    if let Some(output) = shot {
        let mut canvas = Canvas::new();
        canvas.reset(size[0], size[1]);
        studio.draw(&mut canvas);
        capture::capture(&canvas, &output)?;
        eprintln!("Offscreen output: {}", output.display());
        return Ok(());
    }
    window::run(studio, size == [900, 640])
}
