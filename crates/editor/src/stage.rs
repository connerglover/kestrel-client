//! Draws the page on its canvas and the editor over it.
use crate::Editor;
use kestrel_interface::{Ui, gpu::Renderer, ui::Area};

const CANVAS: [f32; 4] = [0.082, 0.082, 0.082, 1.];

pub struct Stage {
    renderer: Renderer,
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    page: Option<([u32; 2], wgpu::TextureView)>,
}
impl Stage {
    /// `format` is what the page's own renderer and the host's output use.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: Renderer::new(device, queue, format),
            device: device.clone(),
            format,
            page: None,
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        editor: &mut Editor,
        page: &mut Renderer,
        ui: &mut Ui,
        dpi: f32,
        size: [u32; 2],
        behind: Option<&wgpu::TextureView>,
        output: &wgpu::TextureView,
    ) {
        if self.page.as_ref().is_none_or(|p| p.0 != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("edited page"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            });
            self.page = Some((size, texture.create_view(&Default::default())));
        }
        let Some((_, view)) = &self.page else { return };
        let at = editor.page_area();
        let at = Area {
            x: at.x * dpi,
            y: at.y * dpi,
            w: at.w * dpi,
            h: at.h * dpi,
        };
        page.draw_page(ui, dpi * editor.zoom, size, at, CANVAS, behind, view);
        self.renderer
            .draw_over(&mut editor.chrome, dpi, size, Some(view), output);
    }
}
