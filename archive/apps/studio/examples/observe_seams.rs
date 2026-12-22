//! Offscreen seam observations. Input is one minimum corner per line; stdout
//! contains six before/after pairs of row-major RGBA8 frames per corner.
use kestrel_scene::{
    Cells, Region,
    gpu::Camera,
    session::{Budget, Epoch, Frame, Scene},
};
use kestrel_studio::{capture, paint::Canvas};
use std::{
    collections::BTreeMap,
    error::Error,
    f32::consts::{FRAC_PI_2, PI},
    io::{self, BufRead, Write},
    sync::Arc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SIZE: u32 = 128;
const SECTIONS: usize = 3 * 3 * 16;

struct Fixture {
    scene: Scene,
    epoch: Epoch,
    sections: BTreeMap<Region, Arc<Cells>>,
    sequence: u64,
    frame: u64,
}

impl Fixture {
    fn new(gpu: &capture::Offscreen, origin: Region) -> Result<Self> {
        let scene = Scene::new(gpu.device(), capture::FORMAT, SECTIONS, [[255; 4]; 256]);
        let epoch = scene.epoch();
        let mut fixture = Self {
            scene,
            epoch,
            sections: BTreeMap::new(),
            sequence: 0,
            frame: 0,
        };
        let [cx, _, cz] = origin.map(|n| n.div_euclid(16));
        let air = Arc::new([0; 4096]);
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                for y in 0..16 {
                    fixture.push([x, y, z], air.clone())?;
                }
            }
        }
        for x in 0..2 {
            for y in 0..2 {
                for z in 0..2 {
                    fixture.edit([origin[0] + x, origin[1] + y, origin[2] + z], 1)?;
                }
            }
        }
        Ok(fixture)
    }

    fn push(&mut self, region: Region, cells: Arc<Cells>) -> Result<()> {
        self.sequence += 1;
        self.scene
            .update(&self.epoch, self.sequence, region, Some(cells.clone()))
            .map_err(|e| format!("Scene update {region:?}: {e:?}"))?;
        self.sections.insert(region, cells);
        Ok(())
    }

    fn edit(&mut self, pos: Region, value: u8) -> Result<()> {
        let region = pos.map(|n| n.div_euclid(16));
        let [x, y, z] = pos.map(|n| n.rem_euclid(16) as usize);
        let mut cells = **self.sections.get(&region).ok_or("Cell outside fixture")?;
        cells[x + 16 * y + 256 * z] = value;
        self.push(region, Arc::new(cells))
    }

    fn settled(
        &mut self,
        gpu: &mut capture::Offscreen,
        canvas: &Canvas,
        camera: Camera,
    ) -> Result<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            self.frame += 1;
            let mut pending = true;
            let (pixels, _) = gpu.readback_with(canvas, |queue, encoder, target, _| {
                let metrics = self
                    .scene
                    .render(
                        queue,
                        encoder,
                        Frame {
                            epoch: &self.epoch,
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
                return Err("Timed out waiting for seam meshes".into());
            }
        }
    }
}

fn main() -> Result<()> {
    let mut gpu = capture::Offscreen::new()?;
    let mut canvas = Canvas::new();
    canvas.reset(SIZE, SIZE);
    let mut output = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let coords = line?
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<Vec<i32>, _>>()?;
        let origin: Region = coords
            .try_into()
            .map_err(|_| "Expected three coordinates")?;
        if !(0..=254).contains(&origin[1]) || [origin[0], origin[2]].contains(&i32::MAX) {
            return Err("Corner exceeds fixture bounds".into());
        }
        let mut fixture = Fixture::new(&gpu, origin)?;
        for (side, (yaw, pitch)) in [
            (FRAC_PI_2, 0.),
            (-FRAC_PI_2, 0.),
            (0., FRAC_PI_2),
            (0., -FRAC_PI_2),
            (PI, 0.),
            (0., 0.),
        ]
        .into_iter()
        .enumerate()
        {
            let mut eye = origin.map(|v| f64::from(v) + 1.);
            eye[side / 2] += if side % 2 == 0 { -5. } else { 5. };
            let camera = Camera {
                eye,
                yaw,
                pitch,
                fov_y: FRAC_PI_2,
                near: 0.1,
                far: 32.,
            };
            output.write_all(&fixture.settled(&mut gpu, &canvas, camera)?)?;
            let mut corner = origin;
            corner[side / 2] += (side % 2) as i32;
            fixture.edit(corner, 0)?;
            output.write_all(&fixture.settled(&mut gpu, &canvas, camera)?)?;
            fixture.edit(corner, 1)?;
        }
    }
    output.flush()?;
    Ok(())
}
