//! Offscreen geometry observations through the scene stream and GPU.
//! Each line replaces the scene with zero or more material/min/max boxes.
//! The response is five raw 256x256 RGBA8 frames in -X, +X, -Z, +Z, +Y order.
use kestrel_scene::{
    Cells, EDGE, Region,
    gpu::Camera,
    material::Materials,
    session::{Budget, Frame, Scene},
};
use kestrel_studio::{capture, paint::Canvas};
use std::{
    collections::BTreeMap,
    error::Error,
    f32::consts::{FRAC_PI_2, FRAC_PI_3, PI},
    io::{self, BufRead, Write},
    sync::Arc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SIZE: u32 = 256;
const ORIGIN: Region = [0, 70, 0];
const EDGE_I32: i32 = EDGE as i32;
type Sections = BTreeMap<Region, Cells>;

fn tile(color: [u8; 4]) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header()?.write_image_data(&color)?;
    }
    Ok(png)
}

fn sections(line: &str) -> Result<Sections> {
    let values = line
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let (boxes, remainder) = values.as_chunks::<7>();
    if !remainder.is_empty() {
        return Err("Expected seven integers per box".into());
    }

    let mut sections = Sections::new();
    for &[material, x0, y0, z0, x1, y1, z1] in boxes {
        if !matches!(material, 1 | 2)
            || [x0, y0, z0, x1, y1, z1]
                .iter()
                .any(|n| !(-16..=32).contains(n))
            || x0 >= x1
            || y0 >= y1
            || z0 >= z1
        {
            return Err("Invalid material or half-open box bounds".into());
        }
        for z in z0..z1 {
            for y in y0..y1 {
                for x in x0..x1 {
                    let position = [x, y, z];
                    let region = std::array::from_fn(|axis| {
                        ORIGIN[axis] + position[axis].div_euclid(EDGE_I32)
                    });
                    let [lx, ly, lz] = position.map(|n| n.rem_euclid(EDGE_I32) as usize);
                    let cells = sections.entry(region).or_insert([0; EDGE.pow(3)]);
                    cells[lx + EDGE * (ly + EDGE * lz)] = material as u8;
                }
            }
        }
    }
    Ok(sections)
}

struct Observer {
    scene: Scene,
    gpu: capture::Offscreen,
    canvas: Canvas,
    sections: Sections,
    sequence: u64,
    frame: u64,
}

impl Observer {
    fn new() -> Result<Self> {
        let gpu = capture::Offscreen::new()?;
        let mut scene = Scene::new(gpu.device(), capture::FORMAT, 27, [[255; 4]; 256]);
        let white = tile([255, 255, 255, 255])?;
        let red = tile([128, 32, 32, 255])?;
        let materials = Materials::decode([(1, white.as_slice()), (2, red.as_slice())])?;
        scene
            .set_materials(&scene.epoch(), gpu.queue(), Arc::new(materials))
            .map_err(|e| format!("Geometry materials: {e:?}"))?;
        let mut canvas = Canvas::new();
        canvas.reset(SIZE, SIZE);
        Ok(Self {
            scene,
            gpu,
            canvas,
            sections: Sections::new(),
            sequence: 0,
            frame: 0,
        })
    }

    fn replace(&mut self, next: Sections) -> Result<()> {
        let removed = self.sections.keys().filter(|r| !next.contains_key(*r));
        let updated = next
            .iter()
            .filter(|(r, cells)| self.sections.get(*r) != Some(*cells));
        let changes = removed
            .map(|&r| (r, None))
            .chain(updated.map(|(&r, cells)| (r, Some(Arc::new(*cells)))));
        let epoch = self.scene.epoch();
        for (region, cells) in changes {
            self.sequence += 1;
            self.scene
                .update(&epoch, self.sequence, region, cells)
                .map_err(|e| format!("Scene update {region:?}: {e:?}"))?;
        }
        self.sections = next;
        Ok(())
    }

    fn settled(&mut self, camera: Camera) -> Result<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let epoch = self.scene.epoch();
        loop {
            self.frame += 1;
            let mut pending = true;
            let (pixels, _) =
                self.gpu
                    .readback_with(&self.canvas, |queue, encoder, target, _| {
                        let metrics = self
                            .scene
                            .render(
                                queue,
                                encoder,
                                Frame {
                                    epoch: &epoch,
                                    number: self.frame,
                                    target,
                                    camera,
                                    budget: Budget::default(),
                                },
                            )
                            .map_err(|e| format!("Scene render: {e:?}"))?;
                        pending = metrics.pending != 0;
                        Ok(true)
                    })?;
            if !pending {
                return Ok(pixels);
            }
            if Instant::now() >= deadline {
                return Err("Timed out waiting for geometry meshes".into());
            }
        }
    }
}

fn main() -> Result<()> {
    let mut observer = Observer::new()?;
    let center = ORIGIN.map(|region| f64::from(region * EDGE_I32) + 8.);
    let mut output = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        observer.replace(sections(&line?)?)?;
        for (axis, offset, yaw, pitch) in [
            (0, -64., FRAC_PI_2, 0.),
            (0, 64., -FRAC_PI_2, 0.),
            (2, -64., PI, 0.),
            (2, 64., 0., 0.),
            (1, 64., 0., -FRAC_PI_2),
        ] {
            let mut eye = center;
            eye[axis] += offset;
            let camera = Camera {
                eye,
                yaw,
                pitch,
                fov_y: FRAC_PI_3,
                near: 0.1,
                far: 256.,
            };
            output.write_all(&observer.settled(camera)?)?;
        }
        output.flush()?;
    }
    Ok(())
}
