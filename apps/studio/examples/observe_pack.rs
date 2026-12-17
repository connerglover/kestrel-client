//! Offline Kestrel-side observation only. Input is a trusted local fixture
//! root followed by high-to-low overrides. --reload starts another selection.
use kestrel_scene::{
    gpu::{Camera, Renderer},
    mesh::mesh,
    stream::Ready,
};
use kestrel_studio::{capture, paint::Canvas, resources::PreparedResources};
use std::{error::Error, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let base = PathBuf::from(args.next().ok_or("Expected a base folder")?);
    let args: Vec<_> = args.map(PathBuf::from).collect();
    let mut gpu = capture::Offscreen::new()?;
    let mut scene = Renderer::new(gpu.device(), capture::FORMAT);
    // Two adjacent material swatches with the same normal and illumination.
    let cells = std::array::from_fn(|i| if i % 16 < 8 { 1 } else { 2 });
    let batch = Ready {
        region: [0; 3],
        revision: 1,
        mesh: mesh(&cells, &[[255; 4]; 256], [None; 6]),
    };
    scene.upload(&batch).map_err(|_| "Mesh rejected")?;
    let camera = Camera {
        eye: [8., 8., 32.],
        yaw: 0.,
        pitch: 0.,
        fov_y: std::f32::consts::FRAC_PI_2,
        near: 0.1,
        far: 90.,
    };
    let mut canvas = Canvas::new();
    canvas.reset(512, 512);
    for paths in args.split(|arg| arg.as_os_str() == "--reload") {
        let resources = PreparedResources::load(
            Some(&base),
            paths,
            &[(1, "blocks/stone"), (2, "blocks/dirt")],
        )
        .map_err(|e| e.to_string())?;
        scene.set_materials(gpu.queue(), &resources.materials);
        let (pixels, _) = gpu.readback_with(&canvas, |q, e, t, size| {
            let stats = scene
                .render(q, e, t, size, camera)
                .map_err(|_| "Render failed")?;
            if stats.draws != 1 {
                return Err("Missing swatches".into());
            }
            Ok(true)
        })?;
        let mut samples = [[0u8; 3]; 2];
        for (side, rgb) in samples.iter_mut().enumerate() {
            let start = 144 + 128 * side;
            let offset = 4 * (144 * 512 + start);
            rgb.copy_from_slice(&pixels[offset..offset + 3]);
            for y in 144..368 {
                for x in start..start + 96 {
                    let i = 4 * (y * 512 + x);
                    if pixels[i..i + 3] != *rgb {
                        return Err("Nonuniform swatch".into());
                    }
                }
            }
        }
        println!("{samples:?}");
    }
    Ok(())
}
