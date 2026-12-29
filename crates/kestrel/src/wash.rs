//! Changes to the whole picture: motion blur, and colors for players who can't tell some apart.
//! Both follow what the add-on of 1.8.9 does, see `blur` and `Colors.java` there.
use kestrel_seam::Lent;

const CODE: &str = r"
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> how: vec4f;

@vertex fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn trail(@builtin(position) at: vec4f) -> @location(0) vec4f {
  return vec4f(textureLoad(picture, vec2i(at.xy), 0).rgb, how.x);
}
// What each kind of eye sees, by Machado, Oliveira and Fernandes (2009). What is lost goes to
// the other colors.
@fragment fn colors(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let bend = how.z;
  let c = pow(textureLoad(picture, vec2i(at.xy), 0).rgb, vec3f(bend));
  var eye = mat3x3f(1.255528, -0.078411, 0.004733, -0.076749, 0.930809, 0.691367, -0.178779, 0.147602, 0.303900);
  if how.x == 1.0 {
    eye = mat3x3f(0.152286, 0.114503, -0.003882, 1.052583, 0.786281, -0.048116, -0.204868, 0.099216, 1.051998);
  } else if how.x == 2.0 {
    eye = mat3x3f(0.367322, 0.280085, -0.011820, 0.860646, 0.672501, 0.042940, -0.227968, 0.047413, 0.968881);
  }
  let lost = c - eye * c;
  var moved = vec3f(0.0, 0.7 * lost.r + lost.g, 0.7 * lost.r + lost.b);
  if how.x == 3.0 { moved = vec3f(lost.r + 0.7 * lost.b, lost.g + 0.7 * lost.b, 0.0); }
  return vec4f(pow(clamp(c + moved * how.y, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / bend)), 1.0);
}
";

/// One of the two, with a copy of the picture that it reads.
pub struct Wash {
    copy: wgpu::Texture,
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    how: wgpu::Buffer,
}
impl Wash {
    fn new(lent: &Lent<'_>, code: &str) -> Self {
        let device = lent.device;
        let format = lent.picture.format();
        let copy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Kestrel wash"),
            size: lent.picture.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let how = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Kestrel wash"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Kestrel wash"),
            source: wgpu::ShaderSource::Wgsl(CODE.into()),
        });
        let blend = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Kestrel wash"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("corner"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(code),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // The new picture is opaque, so blending is right for both.
                    blend: Some(wgpu::BlendState {
                        color: blend,
                        alpha: blend,
                    }),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view = copy.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Kestrel wash"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: how.as_entire_binding(),
                },
            ],
        });
        Self {
            copy,
            pipe,
            group,
            how,
        }
    }
    fn fits(&self, lent: &Lent<'_>) -> bool {
        self.copy.size() == lent.picture.size() && self.copy.format() == lent.picture.format()
    }
    fn keep(&self, lent: &mut Lent<'_>) {
        let from = lent.picture.as_image_copy();
        lent.encoder
            .copy_texture_to_texture(from, self.copy.as_image_copy(), self.copy.size());
    }
    fn draw(&self, lent: &mut Lent<'_>, how: [f32; 4]) {
        let bytes: Vec<u8> = how.iter().flat_map(|n| n.to_ne_bytes()).collect();
        lent.queue.write_buffer(&self.how, 0, &bytes);
        let view = lent.picture.create_view(&Default::default());
        let mut pass = lent.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Kestrel wash"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// How much of the last frame stays, for a frame that took this many seconds. `much` is what
/// stays 60 times a second.
fn stays(much: f32, passed: f32) -> f32 {
    much.powf(passed.min(0.2) * 60.).min(0.96)
}
/// Lay the frame before over this one, and keep the result for the next.
pub fn trail(own: &mut Option<Wash>, lent: &mut Lent<'_>, much: f32, passed: f32) {
    match own.take_if(|w| w.fits(lent)) {
        Some(wash) => {
            wash.draw(lent, [stays(much, passed), 0., 0., 0.]);
            wash.keep(lent);
            *own = Some(wash);
        }
        None => own.insert(Wash::new(lent, "trail")).keep(lent),
    }
}
/// Move colors away from those that `kind` of eye takes for the same.
pub fn colors(own: &mut Option<Wash>, lent: &mut Lent<'_>, kind: f32, help: f32) {
    let wash = match own.take_if(|w| w.fits(lent)) {
        Some(wash) => wash,
        None => Wash::new(lent, "colors"),
    };
    wash.keep(lent);
    let format = lent.picture.format();
    // Such a picture gives its light as it is.
    let bend = if format.has_srgb_suffix() { 1. } else { 2.2 };
    wash.draw(lent, [kind.round(), help, bend, 0.]);
    *own = Some(wash);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_trail_fades_as_fast_at_any_frame_rate() {
        let slow = super::stays(0.5, 1. / 60.);
        let fast = super::stays(0.5, 1. / 240.).powi(4);
        assert!((slow - 0.5).abs() < 1e-5 && (fast - slow).abs() < 1e-5);
        assert_eq!(super::stays(1., 0.01), 0.96);
    }
}
