//! Measure target masks through the real stream, mesher, materials and GPU.
//! Each fixture unit occupies one region so rail geometry can use sixteenths.
use kestrel_scene::{
    Cells, EDGE, Region,
    gpu::Camera,
    material::Materials,
    session::{Budget, Frame, Scene},
};
use kestrel_studio::{capture, paint::Canvas};
use std::{
    error::Error,
    sync::Arc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const MARKERS: [[u8; 4]; 9] = [
    [255, 32, 32, 255],
    [32, 255, 32, 255],
    [32, 32, 255, 255],
    [255, 255, 32, 255],
    [255, 32, 255, 255],
    [32, 255, 255, 255],
    [255, 128, 32, 255],
    [160, 32, 255, 255],
    [255, 255, 255, 255],
];
fn tile(rgba: [u8; 4]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&rgba)?;
    Ok(bytes)
}

fn wall(case: &str) -> Vec<(Region, Arc<Cells>)> {
    let cube = |id| Arc::new([id; EDGE.pow(3)]);
    let stone = cube(10);
    let pane = cube(11);
    let water = cube(12);
    let rail = Arc::new(std::array::from_fn(|i| {
        let x = i % EDGE;
        let y = i / EDGE % EDGE;
        let z = i / EDGE / EDGE;
        if ((6..10).contains(&x) && (6..10).contains(&z))
            || ((7..9).contains(&z) && matches!(y,6..=8|12..=14))
        {
            13
        } else {
            0
        }
    }));
    let mut blocks = Vec::new();
    for x in -4_i32..=4 {
        for y in -4_i32..=4 {
            let id = match case {
                "unobstructed" => continue,
                "center-gap" if x == 0 && y == 0 => continue,
                "horizontal-slot" if y == 0 => continue,
                "vertical-slot" if x == 0 => continue,
                "lower-half" if y >= 0 => continue,
                "glass" => &pane,
                "fence" if x.abs() <= 1 => &rail,
                "water" if x.abs() <= 1 && y.abs() <= 1 => {
                    for z in [5, 7] {
                        blocks.push(([x, y + 65, z], pane.clone()));
                    }
                    &water
                }
                _ => &stone,
            };
            blocks.push(([x, y + 65, 6], id.clone()));
        }
    }
    blocks
}

struct Fixture {
    scene: Scene,
    gpu: capture::Offscreen,
    canvas: Canvas,
    sequence: u64,
    number: u64,
}
impl Fixture {
    fn new() -> Result<Self> {
        let gpu = capture::Offscreen::new()?;
        let mut palette = [[255; 4]; 256];
        palette[1..10].copy_from_slice(&MARKERS);
        palette[10] = [92, 90, 88, 255];
        palette[13] = [153, 110, 70, 255];
        let glass = tile([204, 244, 255, 52])?;
        let water = tile([22, 104, 195, 112])?;
        let materials = Materials::decode_with_alpha(
            [(11, glass.as_slice(), None), (12, &water, None)],
            &[],
            &[11, 12],
        )?;
        let mut scene = Scene::new(gpu.device(), capture::FORMAT, 128, palette);
        scene
            .set_materials(&scene.epoch(), gpu.queue(), Arc::new(materials))
            .map_err(|e| format!("Materials {e:?}"))?;
        let mut canvas = Canvas::new();
        canvas.reset(512, 384);
        Ok(Self {
            scene,
            gpu,
            canvas,
            sequence: 0,
            number: 0,
        })
    }

    fn update(&mut self, position: Region, cells: Option<Arc<Cells>>) -> Result<()> {
        self.sequence += 1;
        self.scene
            .update(&self.scene.epoch(), self.sequence, position, cells)
            .map_err(|e| format!("Region {e:?}"))?;
        Ok(())
    }
    fn markers(&mut self, mask: u16) -> Result<()> {
        for i in 0..9 {
            let pos = [2 * (i % 3 - 1), 65 + 2 * (i / 3 - 1), 12];
            self.update(
                pos,
                (mask & (1 << i) != 0).then(|| Arc::new([i as u8 + 1; EDGE.pow(3)])),
            )?;
        }
        Ok(())
    }
    fn settled(&mut self) -> Result<Vec<u8>> {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            self.number += 1;
            let mut done = false;
            let (pixels, _) = self.gpu.readback_with(&self.canvas, |q, e, target, _| {
                let metrics = self
                    .scene
                    .render(
                        q,
                        e,
                        Frame {
                            target,
                            epoch: &self.scene.epoch(),
                            number: self.number,
                            camera: Camera {
                                eye: [8., 1048., 8.],
                                yaw: std::f32::consts::PI,
                                pitch: 0.,
                                fov_y: 70_f32.to_radians(),
                                near: 1.6,
                                far: 1024.,
                            },
                            budget: Budget {
                                regions: 128,
                                bytes: 4 << 20,
                            },
                        },
                    )
                    .map_err(|e| format!("Render {e:?}"))?;
                done = metrics.pending == 0;
                Ok(true)
            })?;
            if done {
                if pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
                    return Err("Unexpected output alpha".into());
                }
                return Ok(pixels);
            }
            if Instant::now() >= end {
                return Err("Visibility fixture failed to settle".into());
            }
        }
    }
}

fn changes(frame: &[u8], empty: &[u8]) -> Vec<usize> {
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .zip(empty.as_chunks::<4>().0.iter())
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect()
}

fn main() -> Result<()> {
    let case = std::env::args().nth(1).ok_or("Expected visibility case")?;
    if !matches!(
        case.as_str(),
        "unobstructed"
            | "full-wall"
            | "center-gap"
            | "horizontal-slot"
            | "vertical-slot"
            | "lower-half"
            | "wall-remove"
            | "glass"
            | "water"
            | "fence"
    ) {
        return Err("Unknown visibility case".into());
    }
    let mut f = Fixture::new()?;
    let blocks = wall(&case);
    for (pos, cells) in &blocks {
        f.update(*pos, Some(cells.clone()))?;
    }
    if case == "wall-remove" {
        let wall_only = f.settled()?;
        f.markers(511)?;
        if f.settled()? != wall_only {
            return Err("Grid leaked through initial wall".into());
        }
        for (pos, _) in blocks {
            f.update(pos, None)?;
        }
    }
    f.markers(511)?;
    let full = f.settled()?;
    f.markers(0)?;
    let empty = f.settled()?;
    println!("{:?}", changes(&full, &empty));
    for i in 0..9 {
        f.markers(1 << i)?;
        println!("{:?}", changes(&f.settled()?, &empty));
    }
    Ok(())
}
