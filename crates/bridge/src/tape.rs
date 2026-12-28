//! Keeps what the game says about its world in a file, so a test can draw the
//! same moment again without the game. Recordings hold the game's own pictures
//! and must stay in the ignored `out` folder.
//!
//! A record is its kind, its length and its bytes.

#[cfg(feature = "record")]
mod keep {
    use crate::share::Things;
    use std::{fs::File, io::Write, sync::Mutex, time::Instant};

    struct Tape {
        file: File,
        look: Vec<u8>,
        last: Option<Instant>,
    }
    static TAPE: Mutex<Option<Tape>> = Mutex::new(None);

    fn with(work: impl FnOnce(&mut Tape)) {
        let Some(path) = std::env::var_os("KESTREL_RECORD") else {
            return;
        };
        let Ok(mut slot) = TAPE.lock() else { return };
        if slot.is_none() {
            *slot = File::create(path).ok().map(|file| Tape {
                file,
                look: Vec::new(),
                last: None,
            });
        }
        if let Some(tape) = &mut *slot {
            work(tape);
        }
    }
    fn put(file: &mut File, kind: u8, parts: &[&[u8]]) {
        let length: usize = parts.iter().map(|p| p.len() + 4).sum();
        let _ = file.write_all(&[kind]);
        let _ = file.write_all(&(length as u32).to_ne_bytes());
        for p in parts {
            let _ = file.write_all(&(p.len() as u32).to_ne_bytes());
            let _ = file.write_all(p);
        }
    }
    pub fn write(kind: u8, parts: &[&[u8]]) {
        with(|t| put(&mut t.file, kind, parts));
    }
    pub fn look(bytes: &[u8], size: [u32; 2]) {
        with(|t| t.look = [&size.map(u32::to_ne_bytes).concat(), bytes].concat());
    }
    /// One moment every second, with the pictures the game drew.
    pub fn things(device: &wgpu::Device, queue: &wgpu::Queue, things: &Things, hand: [f32; 2]) {
        with(|t| {
            if t.last.is_some_and(|l| l.elapsed().as_secs_f32() < 1.) {
                return;
            }
            t.last = Some(Instant::now());
            let views = things.world.iter().chain(&things.hand);
            let pictures: Vec<_> = views.map(|v| read(device, queue, v.texture())).collect();
            let hand = hand.map(f32::to_ne_bytes).concat();
            let mut parts: Vec<&[u8]> = vec![&t.look, &hand];
            parts.extend(pictures.iter().map(|p| &**p));
            put(&mut t.file, b'D', &parts);
        });
    }
    fn read(device: &wgpu::Device, queue: &wgpu::Queue, from: &wgpu::Texture) -> Vec<u8> {
        let row = (from.width() * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * from.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        };
        encoder.copy_texture_to_buffer(from.as_image_copy(), to, from.size());
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let bytes = buffer.slice(..).get_mapped_range();
        let bytes = bytes.map(|b| b.to_vec()).unwrap_or_default();
        let rows = bytes.chunks(row as usize);
        rows.flat_map(|r| &r[..from.width() as usize * 4])
            .copied()
            .collect()
    }
}
#[cfg(feature = "record")]
pub use keep::{look, things, write};

/// Draws recorded moments again: `cargo test -p kestrel-bridge --release replay
/// -- --ignored --nocapture`, with these in the environment.
///
/// - `TAPE`: the recording
/// - `OUT`: folder for the pictures
/// - `LOOKS`: looks such as `photoreal3,enhanced2+shadows=false`. With
///   `+skip_hidden=true` hidden terrain is left out
/// - `SHOTS`: which moments, such as `0,3`. All of them if left out
/// - `CARD`: part of a graphics card's name, for trying another one
/// - `MOVE`: how far the camera moves for each picture, such as `0.05,0,0`. It
///   always ends where it was recorded
/// - `TURN`: yaw and pitch in degrees, how far they turn for each picture, and
///   how far the sun is around since noon, such as `90,-60,0.5,0,0.08`
/// - `WEATHER`: rain, thunder, and the age of a bolt that far away in x and z,
///   such as `1,1,0.05,40,-60`
/// - `HAPPEN`: a file with one event on each line: the frame it happens in, how
///   often, and up to which frame. Then the name of a picture or `-`, and the
///   numbers that `Look::happen` takes
/// - `BURNS`: how high the player burns, where 1 is usual
/// - `FILM`: which frames to save as well, such as `10,20`
/// - `LIMITS=low`: no more than what old cards offer
#[cfg(test)]
mod replay {
    use crate::{
        block::Block,
        share::{FORMAT, Things},
        world::{Look, World},
    };
    use kestrel_overlay::Options;
    use std::{fs, path::Path, time::Instant};
    use wgpu::{self as g, util::DeviceExt};

    struct Moment<'a> {
        size: [u32; 2],
        look: &'a [u8],
        hand: [f32; 2],
        pictures: Vec<&'a [u8]>,
    }
    fn number(b: &[u8], at: usize) -> usize {
        u32::from_ne_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
    }
    fn parts(mut b: &[u8]) -> Vec<&[u8]> {
        let mut out = Vec::new();
        while b.len() >= 4 {
            let (one, rest) = b[4..].split_at(number(b, 0));
            out.push(one);
            b = rest;
        }
        out
    }
    fn options(folder: &Path, look: &str) -> Options {
        let mut words = look.split('+');
        let preset = words.next().unwrap();
        let words: Vec<_> = words.filter_map(|w| w.split_once('=')).collect();
        let hidden = words.contains(&("skip_hidden", "true"));
        let changes: Vec<_> = words
            .into_iter()
            .filter(|w| w.0 != "skip_hidden")
            .map(|(k, v)| {
                let plain = v.parse::<f64>().is_ok() || v == "true" || v == "false";
                format!("{k:?}:{}", if plain { v.into() } else { format!("{v:?}") })
            })
            .collect();
        let own = kestrel_store::looks::pack_of(preset).map_or("", |p| p.0);
        let pack = std::env::var("PACK").unwrap_or(own.into());
        let text = format!(
            r#"{{"schema":2,"game":{{"skip_hidden":{hidden}}},"pack":{pack:?},"preset":{preset:?},"shader":{{{}}}}}"#,
            changes.join(",")
        );
        fs::write(folder.join("options.json"), text).unwrap();
        Options::open(&folder.join("options.json"), 70.).unwrap().0
    }
    fn open() -> (g::Device, g::Queue) {
        let mut wanted = g::InstanceDescriptor::new_without_display_handle();
        let backend = if cfg!(target_os = "macos") {
            g::Backends::METAL
        } else {
            g::Backends::VULKAN
        };
        wanted.backends = backend;
        let instance = g::Instance::new(wanted);
        let all = pollster::block_on(instance.enumerate_adapters(backend));
        let card = std::env::var("CARD").unwrap_or("RTX".into());
        for a in &all {
            println!("card {}", a.get_info().name);
        }
        let named = |a: &g::Adapter| a.get_info().name.contains(&card);
        let adapter = all.into_iter().find(named).unwrap();
        let low = std::env::var("LIMITS").is_ok_and(|l| l == "low");
        let wants = kestrel_render::wants(&adapter, !low);
        pollster::block_on(adapter.request_device(&wants)).unwrap()
    }

    #[test]
    #[ignore = "needs a recording of the game, which can't be shared"]
    fn replay() {
        let tape = fs::read(std::env::var("TAPE").unwrap()).unwrap();
        let out = std::env::var("OUT").unwrap();
        fs::create_dir_all(&out).unwrap();
        let looks = std::env::var("LOOKS").unwrap_or("photoreal3".into());
        let shots: Option<Vec<usize>> = std::env::var("SHOTS")
            .ok()
            .map(|s| s.split(',').filter_map(|n| n.parse().ok()).collect());
        let (device, queue) = open();
        let clock = kestrel_render::Clock::new(&device, &queue);
        let dir = Path::new(&out);
        let mut world: Option<World> = None;
        let (mut at, mut shot) = (0, 0);
        while at + 5 <= tape.len() {
            let kind = tape[at];
            let body = &tape[at + 5..at + 5 + number(&tape, at + 1)];
            at += 5 + body.len();
            let list = parts(body);
            match kind {
                b'A' => {
                    let mut bytes = list[0].to_vec();
                    let mut block = Block::new(&mut bytes);
                    let first = options(dir, looks.split(',').next().unwrap());
                    world = Some(
                        World::open(&device, &queue, &first, &mut block, list[1], clock.clone())
                            .unwrap(),
                    );
                }
                b'F' => {
                    let mut bytes = list[0].to_vec();
                    let world = world.as_mut().unwrap();
                    world.feed(&mut Block::new(&mut bytes)).unwrap();
                }
                b'M' => {
                    let n = |i: usize| number(list[0], i * 4) as i32;
                    let world = world.as_mut().unwrap();
                    world.mesh([n(0), n(1), n(2)], n(3) as usize, list[1]);
                }
                b'D' => {
                    let here = shot;
                    shot += 1;
                    if shots.as_ref().is_some_and(|s| !s.contains(&here)) {
                        continue;
                    }
                    let size = [number(list[0], 0) as u32, number(list[0], 4) as u32];
                    let hand = [0, 4].map(|i| f32::from_bits(number(list[1], i) as u32));
                    let moment = Moment {
                        size,
                        look: &list[0][8..],
                        hand,
                        pictures: list[2..].to_vec(),
                    };
                    let world = world.as_mut().unwrap();
                    for (i, look) in looks.split(',').enumerate() {
                        let options = options(dir, look);
                        world.again();
                        if let Some(problem) = world.settle(&options) {
                            panic!("{problem}");
                        }
                        let name = format!("{here}-{i}.png");
                        let ms = draw(&device, &queue, world, &moment, &dir.join(&name));
                        let ([shown, left], drawn) = world.counts();
                        println!(
                            "{name} {look}: {ms:.2} ms, {shown} sections, {left} hidden, {drawn:?}"
                        );
                    }
                }
                _ => panic!("Not a recording."),
            }
        }
        println!("{shot} moments");
    }

    fn draw(
        device: &g::Device,
        queue: &g::Queue,
        world: &mut World,
        moment: &Moment,
        to: &Path,
    ) -> f64 {
        let picture = |i: usize| {
            let format = [FORMAT, g::TextureFormat::R32Float][i % 2];
            let [width, height] = moment.size;
            let described = g::TextureDescriptor {
                label: None,
                size: g::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format,
                usage: g::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            };
            let bytes = moment.pictures[i];
            let t = device.create_texture_with_data(queue, &described, Default::default(), bytes);
            t.create_view(&Default::default())
        };
        let views: Vec<_> = (0..4).map(picture).collect();
        let mut bytes = moment.look.to_vec();
        let mut look = Look::read(&mut Block::new(&mut bytes)).unwrap();
        let step: Vec<f32> = std::env::var("MOVE")
            .unwrap_or_default()
            .split(',')
            .filter_map(|n| n.parse().ok())
            .collect();
        let turn: Vec<f32> = std::env::var("TURN")
            .unwrap_or_default()
            .split(',')
            .filter_map(|n| n.parse().ok())
            .collect();
        let weather: Vec<f32> = std::env::var("WEATHER")
            .unwrap_or_default()
            .split(',')
            .filter_map(|n| n.parse().ok())
            .collect();
        let fresh = || kestrel_scene::readback::Target::new(device, FORMAT, moment.size).unwrap();
        let mut target = fresh();
        world.sun_view(&look);
        let text = std::env::var("HAPPEN").ok();
        let text = text
            .map(|f| fs::read_to_string(f).unwrap())
            .unwrap_or_default();
        let film: Vec<u32> = std::env::var("FILM")
            .unwrap_or_default()
            .split(',')
            .filter_map(|n| n.parse().ok())
            .collect();
        let save = |target: kestrel_scene::readback::Target, to: &Path| {
            let encoder = device.create_command_encoder(&Default::default());
            let pixels = target.read(queue, encoder).unwrap();
            let [w, h] = moment.size;
            image::save_buffer(to, &pixels, w, h, image::ColorType::Rgba8).unwrap();
        };
        let burns = std::env::var("BURNS").ok().and_then(|n| n.parse().ok());
        world.burns(burns.unwrap_or(0.));
        let mut start = Instant::now();
        const FRAMES: u32 = 48;
        const WARM: u32 = 16;
        for i in 0..WARM + FRAMES {
            if i == WARM {
                device.poll(g::PollType::wait_indefinitely()).unwrap();
                start = Instant::now();
            }
            let things = Things {
                world: [views[0].clone(), views[1].clone()],
                hand: [views[2].clone(), views[3].clone()],
                parts: None,
                casts: None,
            };
            if step.len() == 3 {
                // Behind two matrices and the cell that the eye is in.
                const AT: usize = 2 * 64 + 12;
                let mut bytes = moment.look.to_vec();
                for (k, by) in step.iter().enumerate() {
                    let to = AT + k * 4..AT + k * 4 + 4;
                    let old = f32::from_ne_bytes(bytes[to.clone()].try_into().unwrap());
                    let left = (WARM + FRAMES - 1 - i) as f32;
                    bytes[to].copy_from_slice(&(old - by * left).to_ne_bytes());
                }
                look = Look::read(&mut Block::new(&mut bytes)).unwrap();
            }
            if turn.len() == 5 {
                let left = (WARM + FRAMES - 1 - i) as f32;
                look.turn(turn[0] - turn[2] * left, turn[1] - turn[3] * left, turn[4]);
            }
            if weather.len() == 5 {
                look.weather(std::array::from_fn(|i| weather[i]));
            }
            look.quiet();
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                let words: Vec<_> = line.split_whitespace().collect();
                let number = |i: usize| words[i].parse::<f32>().unwrap();
                let (from, often, to) = (number(0) as u32, number(1) as i32, number(2) as u32);
                if (from..=to).contains(&i) {
                    let picture = world.picture(words[3]);
                    let numbers: Vec<f32> = (4..words.len()).map(number).collect();
                    (0..often).for_each(|_| look.happen(&numbers, picture));
                }
            }
            let seconds = 20. + f64::from(i) / 60.;
            world.draw(
                &look,
                seconds,
                moment.size,
                things,
                moment.hand,
                &mut crate::far::Far::new(device),
                target.view(),
            );
            if film.contains(&i) {
                let done = std::mem::replace(&mut target, fresh());
                save(done, &to.with_extension(format!("{i}.png")));
            }
        }
        device.poll(g::PollType::wait_indefinitely()).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000. / f64::from(FRAMES);
        save(target, to);
        ms
    }
}
