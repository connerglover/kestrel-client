//! Test-only alternate window for Studio. The browser supplies the physical
//! input surface only. Draw, hit testing, KSS, profiles and guests run in Rust.
//! No socket, no desktop event dispatch, no access to a player's data directory.
use kestrel_studio::{Studio, capture::Offscreen, paint::Canvas};
use std::io::{self, BufRead, Write};
use winit::keyboard::KeyCode as K;

fn key(code: &str) -> K {
    match code {
        "ArrowLeft" => K::ArrowLeft,
        "ArrowRight" => K::ArrowRight,
        "ArrowUp" => K::ArrowUp,
        "ArrowDown" => K::ArrowDown,
        "ShiftLeft" => K::ShiftLeft,
        "ShiftRight" => K::ShiftRight,
        "ControlLeft" => K::ControlLeft,
        "ControlRight" => K::ControlRight,
        "Escape" => K::Escape,
        "Tab" => K::Tab,
        "Enter" => K::Enter,
        "Home" => K::Home,
        "End" => K::End,
        "Delete" => K::Delete,
        "Backspace" => K::Backspace,
        "Space" => K::Space,
        "KeyW" => K::KeyW,
        "KeyA" => K::KeyA,
        "KeyS" => K::KeyS,
        "KeyD" => K::KeyD,
        "KeyH" => K::KeyH,
        "KeyZ" => K::KeyZ,
        "KeyY" => K::KeyY,
        _ => K::F24, // printable data still arrives via the text channel
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir_in("out")?;
    let open = || Studio::open(temp.path(), std::path::Path::new("out/plugins"));
    let mut studio = open()?;
    let mut gpu = Offscreen::new()?;
    let mut c = Canvas::new();
    let mut stdout = io::stdout().lock();
    let (mut w, mut h) = (1320, 790);
    for line in io::stdin().lock().lines() {
        let line = line?;
        let args = line.split_ascii_whitespace().collect::<Vec<_>>();
        match args.as_slice() {
            ["open"] => {
                studio = open()?;
                studio.focus(true);
            }
            ["size", x, y] => {
                w = x.parse::<u32>()?.clamp(720, 2560);
                h = y.parse::<u32>()?.clamp(480, 1600);
            }
            ["pointer", x, y, b] => studio.pointer([x.parse()?, y.parse()?], *b == "1"),
            ["key", code, down, repeat, scalar] => {
                let ch = char::from_u32(scalar.parse()?)
                    .filter(|c| !c.is_control())
                    .map(|c| c.to_string());
                studio.keyboard(key(code), *down == "1", *repeat == "1", ch.as_deref())
            }
            ["focus", v] => studio.focus(*v == "1"),
            ["frame"] => {
                c.reset(w, h);
                studio.draw(&mut c);
                let (pixels, _) = gpu.readback(&c)?;
                let mut bytes = Vec::new();
                let mut enc = png::Encoder::new(&mut bytes, w, h);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.set_compression(png::Compression::Fastest);
                enc.write_header()?.write_image_data(&pixels)?;
                stdout.write_all(&(bytes.len() as u32).to_le_bytes())?;
                stdout.write_all(&bytes)?;
                stdout.flush()?;
                studio.presented();
                continue;
            }
            _ => return Err("Unrecognized review input".into()),
        }
        // Commit the hit map before the next event, including when several
        // events are batched between pixel transfers.
        c.reset(w, h);
        studio.draw(&mut c);
    }
    Ok(())
}
