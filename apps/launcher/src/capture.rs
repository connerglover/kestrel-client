//! Draws the real interface to a PNG without opening a window.
use crate::{
    desk::{Ask, Desk},
    library::Result,
};
use kestrel_editor::Stage;
use kestrel_interface::{
    Value,
    gpu::{Renderer, SCENE},
    theme::Picture,
    ui::Grab,
};
use kestrel_scene::readback::Target;
use std::{fs, path::Path};

/// Pretend that this picture is behind the window.
pub fn behind(desk: &mut Desk, file: &Path) -> Result<()> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .map_err(|e| e.to_string())?;
    let mut rgba = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let info = reader.next_frame(&mut rgba).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba {
        return Err("Use a picture with four channels.".into());
    }
    let picture = Picture {
        width: info.width,
        height: info.height,
        rgba,
    };
    desk.set_desktop([0, 0], picture);
    desk.place_desktop([0, 0], 1.);
    Ok(())
}

fn update(desk: &mut Desk, now: f64, size: [f32; 2]) {
    match &mut desk.editor {
        Some(editor) => editor.update(&mut desk.ui, now, size, size, 1.),
        None => desk.ui.update(now, size),
    }
}

pub fn save(
    desk: &mut Desk,
    file: &Path,
    size: [u32; 2],
    dpi: f32,
    sets: &[String],
    clicks: &[[f32; 2]],
    hour: Option<f64>,
) -> Result<()> {
    for set in sets {
        let (name, value) = set.split_once('=').ok_or("Use --set name=value.")?;
        let value = match value {
            "true" => true.into(),
            "false" => false.into(),
            text => text
                .parse::<f64>()
                .map_or_else(|_| text.into(), Value::from),
        };
        if !desk.ui.set_state(name, value) {
            return Err(format!("This theme has no state called {name}."));
        }
    }
    desk.hour = hour;
    if let Ask::Do(work) = desk.look_home() {
        desk.worked(work.run(&mut |_| {}));
    }
    desk.fly(size, dpi);
    desk.refresh();
    let logical = size.map(|s| s as f32 / dpi);
    // Let entrances finish.
    for step in 0..4 {
        update(desk, f64::from(step) * 11., logical);
    }
    for (n, at) in clicks.iter().copied().enumerate() {
        if let Some(editor) = &mut desk.editor {
            editor.pointer_moved(&mut desk.ui, Some(at));
            let _: Grab = editor.pointer_down(&mut desk.ui, Default::default());
            editor.pointer_up(&mut desk.ui);
        } else {
            desk.ui.pointer_moved(Some(at));
            desk.ui.pointer_down();
            desk.ui.pointer_up();
            // Nothing here opens a window or starts a game.
            let mut asks = desk.work();
            while let Some(ask) = asks.pop() {
                if let Ask::Do(work) = ask {
                    asks.extend(desk.worked(work.run(&mut |_| {})));
                }
            }
        }
        for step in 4..8 {
            update(desk, (n * 4 + step) as f64 * 11., logical);
        }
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
    if let Some(editor) = &mut desk.editor {
        let mut stage = Stage::new(&device, &queue, SCENE);
        let ui = &mut desk.ui;
        stage.draw(editor, &mut renderer, ui, dpi, size, None, target.view());
    } else {
        renderer.draw(&mut desk.ui, dpi, size, target.view());
    }
    let encoder = device.create_command_encoder(&Default::default());
    let pixels = target.read(&queue, encoder).map_err(|e| error(&e))?;
    let output = fs::File::create(file).map_err(|e| error(&e))?;
    let mut encoder = png::Encoder::new(output, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| error(&e))?;
    writer.write_image_data(&pixels).map_err(|e| error(&e))
}
