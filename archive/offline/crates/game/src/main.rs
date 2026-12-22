#![forbid(unsafe_code)]
//! Local, deterministic replay probe. No device polling, sessions or saves.
use kestrel_game::{Action, Simulation, camera, clock::Clock, faces::Faces, input::Keys};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "kestrel-replay SOURCE_ROOT capture.png < steps.txt\nEach row: ticks keys dx dy click. Keys WASD, J jump, R sprint, C sneak, - idle. Click - break stone dirt grass oak.";
const SIZE: [u32; 2] = [640, 360];
const LIMIT: u64 = 65536;

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let [root, dest] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let name = dest
        .to_str()
        .and_then(|s| s.strip_suffix(".png"))
        .ok_or(USAGE)?;
    if name.is_empty()
        || name.len() > 80
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || matches!(
            name.to_ascii_uppercase().as_str(),
            "AUX" | "NUL" | "CON" | "PRN"
        )
        || (name.len() == 4
            && matches!(&name[..3].to_ascii_uppercase()[..], "LPT" | "COM")
            && name.as_bytes()[3].is_ascii_digit())
    {
        return Err("use a fresh local PNG filename".into());
    }
    let mut text = String::new();
    io::stdin().take(LIMIT + 1).read_to_string(&mut text)?;
    let mut trace = Vec::new();
    let sim = replay(&text, &mut trace)?;
    let faces = Faces::load(&Path::new(root).join("files/assets/minecraft/textures/blocks"))?;
    let bytes = capture(&sim, &faces)?;
    let mut file = File::create_new(dest)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    io::stdout().lock().write_all(&trace)?;
    Ok(())
}

fn replay(text: &str, trace: &mut impl Write) -> Result<Simulation> {
    if text.len() > LIMIT as usize {
        return Err("input too long".into());
    }
    let mut sim = Simulation::default();
    let mut clock = Clock::default();
    let mut tick = 0_u32;
    writeln!(
        trace,
        "tick,x,y,z,vx,vy,vz,yaw,pitch,grounded,wall,sprinting,edit"
    )?;
    for (line, row) in text.lines().enumerate() {
        let row = row.split('#').next().unwrap_or("").trim();
        if row.is_empty() {
            continue;
        }
        let fields = row.split_ascii_whitespace().collect::<Vec<_>>();
        let invalid = || format!("invalid step on line {}\n{USAGE}", line + 1);
        let [count, keys, dx, dy, click] = fields.as_slice() else {
            return Err(invalid().into());
        };
        let count = count.parse::<u32>().map_err(|_| invalid())?;
        if count == 0
            || count > 12000 - tick
            || (*keys != "-" && !keys.chars().all(|c| "WASDJRC".contains(c)))
        {
            return Err(invalid().into());
        }
        let keys = Keys {
            forward: keys.contains('W'),
            back: keys.contains('S'),
            left: keys.contains('A'),
            right: keys.contains('D'),
            jump: keys.contains('J'),
            sprint: keys.contains('R'),
            sneak: keys.contains('C'),
        };
        let count_axis = |s: &str| s.parse::<i16>().map(i32::from).map_err(|_| invalid());
        sim.turn(count_axis(dx)?, count_axis(dy)?);
        let action = match *click {
            "-" => None,
            "break" => Some(Action::Break),
            "stone" => Some(Action::Place(1)),
            "grass" => Some(Action::Place(2)),
            "dirt" => Some(Action::Place(3)),
            "oak" => Some(Action::Place(5)),
            _ => return Err(invalid().into()),
        };
        let mut result = match action {
            Some(a) => sim.click(a).map_or_else(
                || "miss".to_owned(),
                |[x, y, z]| format!("{click}@{x}:{y}:{z}"),
            ),
            None => String::new(),
        };
        for _ in 0..count {
            for _ in 0..clock.advance(Duration::from_millis(50)) {
                sim.tick(keys);
                tick += 1;
                let [x, y, z] = sim.feet;
                let [vx, vy, vz] = sim.velocity;
                if y < -64. {
                    return Err("trace left supported world".into());
                }
                writeln!(
                    trace,
                    "{tick},{x},{y},{z},{vx},{vy},{vz},{},{},{},{},{},{result}",
                    sim.yaw,
                    sim.pitch,
                    sim.grounded,
                    sim.wall,
                    sim.sprinting()
                )?;
                result.clear();
            }
        }
    }
    if tick == 0 {
        return Err(USAGE.into());
    }
    Ok(sim)
}

// Diagnostic ray projection of the same volume used for movement. No HUD.
fn capture(sim: &Simulation, faces: &Faces) -> Result<Vec<u8>> {
    let [w, h] = SIZE;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let dir = camera::pixel(sim.yaw, sim.pitch, 70., SIZE, [x, y]);
            let sky = [157, 196, 236];
            let color = if let Some(hit) = sim.trace(dir, 48.) {
                let eye = sim.eye();
                let local = std::array::from_fn(|i| {
                    (eye[i] + dir[i] * hit.distance - f64::from(hit.block[i])).clamp(0., 1.)
                });
                let tex = faces.sample(sim.block(hit.block), hit.normal, local);
                let fog = ((hit.distance - 20.) / 28.).clamp(0., 1.);
                std::array::from_fn(|i| {
                    (f64::from(tex[i]) * (1. - fog) + f64::from(sky[i]) * fog).round() as u8
                })
            } else {
                sky
            };
            rgb.extend_from_slice(&color);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgb)?;
    writer.finish()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_can_be_repeated_and_compared() {
        let mut trace = Vec::new();
        let sim = replay("1 - 0 -200 oak\n20 W 0 0 -", &mut trace).unwrap();
        assert!(sim.wall);
        let mut again = Vec::new();
        replay("1 - 0 -200 oak # ahead\n10 W 0 0 -\n10 W 0 0 -", &mut again).unwrap();
        assert_eq!(trace, again);
        assert!(String::from_utf8(trace).unwrap().contains("oak@0:4:3"));
    }
    #[test]
    fn invalid_or_unbounded_traces_fail() {
        for row in [
            "",
            "0 - 0 0 -",
            "1 W 0 0",
            "1 Q 0 0 -",
            "1 R 32768 0 -",
            "1 - 0 0 x",
            "1 - 0 0 -\n12000 - 0 0 -",
            "4294967295 W 0 0 -",
        ] {
            assert!(replay(row, &mut Vec::new()).is_err());
        }
    }
}
