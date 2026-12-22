//! Kestrel-only view probe. Arguments: width height vertical-fov right-turn down-pitch (degrees).
use kestrel_scene::{
    EDGE,
    gpu::{Camera, Renderer},
    mesh::mesh,
    stream::Ready,
};
use kestrel_studio::{capture, paint::Canvas};
use std::error::Error;

// Eight mesh cells per world unit. Translate both eye and markers half a cell
// in X and Y so a single white face is centered at each integer coordinate.
const SCALE: i32 = 8;
const MARKERS: [[i32; 3]; 5] = [[0, 70, 8], [2, 70, 8], [-2, 70, 8], [0, 72, 8], [0, 68, 8]];

fn marker(position: [i32; 3]) -> Ready {
    // Each marker is at a distinct region origin. Keep only the south-facing
    // viewer's near plane of the cell, so oblique views see a flat square.
    let region = position.map(|v| {
        assert_eq!(v * SCALE % EDGE as i32, 0);
        v * SCALE / EDGE as i32
    });
    let mut cells = [0; EDGE.pow(3)];
    cells[0] = 1;
    let mut mesh = mesh(&cells, &[[255; 4]; 256], [None; 6]);
    mesh.indices
        .retain(|&i| mesh.vertices[i as usize].normal() == [0, 0, -1]);
    assert_eq!(mesh.indices.len(), 6);
    Ready {
        region,
        revision: 1,
        mesh,
    }
}

fn capture_mask(
    gpu: &mut capture::Offscreen,
    scene: &mut Renderer,
    canvas: &Canvas,
    camera: Camera,
) -> Result<(), Box<dyn Error>> {
    let (pixels, _) = gpu.readback_with(canvas, |q, e, t, size| {
        scene
            .render(q, e, t, size, camera)
            .map_err(|_| "Render failed")?;
        Ok(true)
    })?;
    // The probe shader emits white without lighting. Validate the distinct
    // blue-grey clear color too, so a blank or stale black target fails.
    let mut mask = Vec::new();
    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        match pixel {
            [255, 255, 255, 255] => mask.push(i),
            [34..=39, 48..=52, 65..=70, 255] => (),
            _ => return Err(format!("Unexpected pixel {i}: {pixel:?}").into()),
        }
    }
    println!("{mask:?}");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<i32> = std::env::args()
        .skip(1)
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    let [width, height, fov, right, down] = args[..] else {
        return Err("Expected width height fov right down".into());
    };
    let mut gpu = capture::Offscreen::new()?;
    let mut scene = Renderer::unlit_probe(gpu.device());
    let markers = MARKERS.map(marker);
    for batch in &markers {
        scene.upload(batch).map_err(|_| "Marker rejected")?;
    }
    let mut canvas = Canvas::new();
    canvas.reset(1280, 720);
    let initial = Camera {
        eye: [0.5, f64::from(70 * SCALE) + 0.5, 0.],
        yaw: std::f32::consts::PI, // South is +Z.
        pitch: 0.,
        fov_y: 70_f32.to_radians(),
        near: 0.1 * SCALE as f32,
        far: 64. * SCALE as f32,
    };
    capture_mask(&mut gpu, &mut scene, &canvas, initial)?;
    canvas.reset(width.try_into()?, height.try_into()?);
    let camera = Camera {
        yaw: initial.yaw + (right as f32).to_radians(),
        pitch: -(down as f32).to_radians(),
        fov_y: (fov as f32).to_radians(),
        ..initial
    };
    capture_mask(&mut gpu, &mut scene, &canvas, camera)?;
    // Attribute pixels of the first complete frame with isolated rerenders.
    for batch in &markers {
        scene.clear();
        scene.upload(batch).map_err(|_| "Marker rejected")?;
        capture_mask(&mut gpu, &mut scene, &canvas, camera)?;
    }
    Ok(())
}
