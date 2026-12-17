use super::{Prepared, graph::Effect};
use wgpu::{self as g, util::DeviceExt};

struct Stage {
    pipeline: g::RenderPipeline,
    inputs: g::BindGroup,
}

/// Immutable frame resources. Only the final external target changes per frame.
pub(crate) struct Post {
    pub scene: g::TextureView,
    buffers: Vec<g::TextureView>,
    stages: Vec<Stage>,
}

fn pipeline(
    device: &g::Device,
    module: &g::ShaderModule,
    format: g::TextureFormat,
) -> g::RenderPipeline {
    device.create_render_pipeline(&g::RenderPipelineDescriptor {
        label: Some("Daylight scene filter"),
        layout: None,
        vertex: g::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(g::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        depth_stencil: None,
        primitive: Default::default(),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Post {
    pub fn build(
        device: &g::Device,
        output: g::TextureFormat,
        linear_blend: bool,
        prepared: &Prepared,
    ) -> Result<Option<Self>, String> {
        let [width, height] = prepared.size;
        if width.max(height) > device.limits().max_texture_dimension_2d
            || u64::from(width) * u64::from(height) > 32 * 1024 * 1024
        {
            return Err("Shader size exceeds the renderer limits".into());
        }
        if prepared.passes() == 0 {
            return Ok(None);
        }
        use g::TextureFormat::*;
        if !matches!(
            output,
            Rgba8Unorm | Rgba8UnormSrgb | Bgra8Unorm | Bgra8UnormSrgb
        ) {
            return Err("Shader path requires an 8-bit RGB or BGR display".into());
        }
        // Keep the raw scene attachment compatible with the current geometry
        // pipeline. Its sRGB view decodes the stored display bytes exactly once.
        let first = if linear_blend { Rgba8UnormSrgb } else { output };
        let srgb = first.add_srgb_suffix();
        let textures: Vec<_> = (0..prepared.passes().min(2))
            .map(|_| {
                device.create_texture(&g::TextureDescriptor {
                    label: Some("Daylight scratch"),
                    size: g::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: g::TextureDimension::D2,
                    format: first,
                    usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: if first == srgb {
                        &[]
                    } else {
                        std::slice::from_ref(&srgb)
                    },
                })
            })
            .collect();
        let scene = textures[0].create_view(&Default::default());
        let buffers: Vec<_> = textures
            .iter()
            .map(|t| {
                t.create_view(&g::TextureViewDescriptor {
                    format: Some(srgb),
                    ..Default::default()
                })
            })
            .collect();
        let module = device.create_shader_module(g::include_wgsl!("post.wgsl"));
        let final_pass = pipeline(device, &module, output);
        let mid = if prepared.passes() > 1 && srgb != output {
            pipeline(device, &module, srgb)
        } else {
            final_pass.clone()
        };
        let mut stages = Vec::with_capacity(prepared.passes());
        for (i, op) in prepared.plan.effects.iter().enumerate() {
            let last = i + 1 == prepared.passes();
            let pipeline = if last { &final_pass } else { &mid };
            let mode = match op {
                Effect::Grade => 0.,
                Effect::Sharpen => 1.,
                Effect::Vignette => 2.,
            };
            let params = [
                prepared.grade,
                [
                    prepared.vignette,
                    mode,
                    if last && !output.is_srgb() { 1. } else { 0. },
                    0.,
                ],
            ];
            let uniform = device.create_buffer_init(&g::util::BufferInitDescriptor {
                label: Some("Daylight parameters"),
                contents: bytemuck::bytes_of(&params),
                usage: g::BufferUsages::UNIFORM,
            });
            let inputs = device.create_bind_group(&g::BindGroupDescriptor {
                label: Some("Daylight input"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(&buffers[i % 2]),
                    },
                    g::BindGroupEntry {
                        binding: 1,
                        resource: uniform.as_entire_binding(),
                    },
                ],
            });
            stages.push(Stage {
                pipeline: pipeline.clone(),
                inputs,
            });
        }
        Ok(Some(Self {
            scene,
            buffers,
            stages,
        }))
    }

    pub fn encode(
        &self,
        encoder: &mut g::CommandEncoder,
        target: &g::TextureView,
        queries: Option<&g::QuerySet>,
    ) {
        for (i, stage) in self.stages.iter().enumerate() {
            let view = if i + 1 == self.stages.len() {
                target
            } else {
                &self.buffers[(i + 1) % 2]
            };
            let mut pass = encoder.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("Daylight post-process"),
                timestamp_writes: crate::gpu::pass_times(queries, i as u32 + 1),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color::BLACK),
                        store: g::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&stage.pipeline);
            pass.set_bind_group(0, &stage.inputs, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
