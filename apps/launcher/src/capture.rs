//! Draws the real interface to a PNG without opening a window.
use crate::{desk::Desk, library::Result};
use kestrel_interface::{
    Value,
    gpu::{Renderer, SCENE},
};
use kestrel_scene::readback::Target;
use std::{fs, path::Path};

pub fn save(desk: &mut Desk, file: &Path, size: [u32; 2], dpi: f32, sets: &[String]) -> Result<()> {
    for set in sets {
        let (name, value) = set.split_once('=').ok_or("Use --set name=value.")?;
        let value = match value {
            "true" => true.into(),
            "false" => false.into(),
            text => Value::from(text),
        };
        if !desk.ui.set_state(name, value) {
            return Err(format!("This theme has no state called {name}."));
        }
    }
    let logical = size.map(|s| s as f32 / dpi);
    // Let entrances finish.
    for step in 0..4 {
        desk.ui.update(f64::from(step) * 11., logical);
    }
    let error = |e: &dyn std::fmt::Display| format!("Could not capture. {e}");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&Default::default())).map_err(|e| error(&e))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|e| error(&e))?;
    let mut renderer = Renderer::new(&device, &queue, SCENE);
    let target = Target::new(&device, SCENE, size).map_err(|e| error(&e))?;
    renderer.draw(&mut desk.ui, dpi, size, target.view());
    let encoder = device.create_command_encoder(&Default::default());
    let pixels = target.read(&queue, encoder).map_err(|e| error(&e))?;
    let output = fs::File::create(file).map_err(|e| error(&e))?;
    let mut encoder = png::Encoder::new(output, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| error(&e))?;
    writer.write_image_data(&pixels).map_err(|e| error(&e))
}
