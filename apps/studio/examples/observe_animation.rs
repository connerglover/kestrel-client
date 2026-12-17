//! GPU readback for the resource animation catalog. No desktop or gameplay.
use kestrel_scene::{
    gpu::{Camera, Renderer},
    mesh::mesh,
    stream::Ready,
};
use kestrel_studio::{capture, paint::Canvas, resources::PreparedResources};
use std::{error::Error, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let pack = PathBuf::from(args.next().ok_or("Expected a local test pack")?);
    let mut blocks = vec![(1, "blocks/stone")];
    let mut restart = false;
    for arg in args {
        if arg == "--two" {
            blocks.push((2, "blocks/dirt"));
        } else if arg == "--restart" {
            restart = true;
        } else {
            return Err("Unknown option".into());
        }
    }
    let mut gpu = capture::Offscreen::new()?;
    let mut scene = Renderer::unlit_probe(gpu.device());
    let mut cells = [0; 4096];
    for (i, &(id, _)) in blocks.iter().enumerate() {
        cells[i] = id;
    }
    let batch = Ready {
        region: [0; 3],
        revision: 1,
        mesh: mesh(&cells, &[[255; 4]; 256], [None; 6]),
    };
    scene.upload(&batch).map_err(|_| "Mesh rejected")?;
    // Two adjacent unit cells project to [16,32) and [32,48) at y=[24,40).
    let camera = Camera {
        eye: [1., 0.5, 3.],
        yaw: 0.,
        pitch: 0.,
        fov_y: std::f32::consts::FRAC_PI_2,
        near: 0.1,
        far: 12.,
    };
    let mut canvas = Canvas::new();
    canvas.reset(64, 64);
    let mut tick = 0;
    for step in 1..=24 {
        if step == 1 || (restart && step == 10) {
            let resources = PreparedResources::load(None, std::slice::from_ref(&pack), &blocks)
                .map_err(|e| e.to_string())?;
            scene.set_materials(gpu.queue(), &resources.materials);
            tick = 0;
        }
        tick += 1;
        let bytes = scene.texture_tick(gpu.queue(), tick);
        if bytes > 16 * blocks.len() || scene.texture_tick(gpu.queue(), tick) != 0 {
            return Err("Unexpected frame table write".into());
        }
        let (frame, _) = gpu.readback_with(&canvas, |q, e, t, size| {
            let stats = scene
                .render(q, e, t, size, camera)
                .map_err(|_| "Render failed")?;
            if stats.draws != 1 || stats.resident_bytes != batch.mesh.upload_bytes() {
                return Err("Swatch geometry changed".into());
            }
            Ok(true)
        })?;
        let mut samples = Vec::new();
        for i in 0..blocks.len() {
            let offset = 4 * (32 * 64 + 24 + 16 * i);
            samples.push(&frame[offset..offset + 3]);
        }
        println!("{samples:?}");
    }
    Ok(())
}
