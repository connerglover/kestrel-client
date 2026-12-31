//! What hides the change between two worlds: the last picture of the one before, a Nether portal
//! over the whole window, and Sparrow's logo while it fades. As `Portal.java` and `Start.java` do
//! for 1.8.9. The game says how much of each shows.
use image::RgbaImage;
use kestrel_seam::{Lent, Veil};

pub const PORTAL: &str = "textures/block/nether_portal.png";

const CODE: &str = r"
struct How { held: f32, level: f32, clock: f32, logo: f32, linear: f32, a: f32, b: f32, c: f32 }
@group(0) @binding(0) var kept: texture_2d<f32>;
@group(0) @binding(1) var ring: texture_2d<f32>;
@group(0) @binding(2) var logo: texture_2d<f32>;
@group(0) @binding(3) var<uniform> how: How;

@vertex fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
// Colors below are as a screen shows them. Some targets want light instead.
fn out(c: vec3f) -> vec3f {
  if how.linear == 0.0 { return c; }
  return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn over(below: vec4f, c: vec3f, a: f32) -> vec4f {
  return vec4f(below.rgb * (1.0 - a) + c * a, below.a * (1.0 - a) + a);
}
@fragment fn veil(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(kept));
  var sum = vec4f(0.0);
  if how.held > 0.0 { sum = over(sum, textureLoad(kept, vec2i(at.xy), 0).rgb, how.held); }
  if how.level > 0.0 {
    let p = at.xy - size / 2.0;
    let far = length(p / (size / 2.0)) / sqrt(2.0);
    let cover = smoothstep(0.0, 1.0, how.level * 1.7 - 0.7 * (1.0 - min(1.0, far)));
    // The far end of the tunnel is dark.
    let light = 0.18 + 0.82 * min(1.0, far * 1.25);
    var c = vec3f(0.13, 0.03, 0.25) * light;
    let edge = f32(textureDimensions(ring).x);
    let steps = max(1.0, floor(f32(textureDimensions(ring).y) / edge));
    let step = floor(how.clock * 20.0) % steps;
    for (var i = 0; i < 5; i++) {
      let n = f32(i);
      let way = fract(how.clock * 0.17 + n / 5.0);
      let wide = size.y * 0.13 * pow(2.0, way * 4.0);
      let turn = n * 0.61 + how.clock * 0.16 * select(-1.0, 1.0, i % 2 == 0);
      let u = vec2f(p.x * cos(turn) + p.y * sin(turn), p.y * cos(turn) - p.x * sin(turn)) / wide;
      let cell = min(floor(fract(u) * edge), vec2f(edge - 1.0));
      let one = textureLoad(ring, vec2i(cell + vec2f(0.0, step * edge)), 0);
      c += one.rgb * vec3f(0.9, 0.7, 1.0) * light * one.a * sin(3.14159265 * way) * 0.34;
    }
    sum = over(sum, out(min(c, vec3f(1.0))), cover);
  }
  if how.logo > 0.0 {
    let wide = vec2f(textureDimensions(logo));
    let one = max(1.0, round(size.x / (wide.x * 4.5)));
    let start = floor((size - wide * one) / 2.0);
    let cell = floor((at.xy - start) / one);
    var c = vec3f(15.0, 20.0, 27.0) / 255.0;
    if all(cell >= vec2f(0.0)) && all(cell < wide) {
      let l = textureLoad(logo, vec2i(cell), 0);
      c = mix(c, l.rgb, l.a);
    }
    sum = over(sum, out(c), how.logo);
  }
  return sum;
}
";

/// The pictures that it is made of. The first one is as large as the window.
pub struct Cloth {
    kept: wgpu::Texture,
    pipe: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    how: wgpu::Buffer,
    /// The world was kept at least once.
    full: bool,
}

fn texture(lent: &Lent<'_>, from: &RgbaImage) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: from.width(),
        height: from.height(),
        depth_or_array_layers: 1,
    };
    let made = lent.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Sparrow veil"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    lent.queue.write_texture(
        made.as_image_copy(),
        from,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(from.width() * 4),
            rows_per_image: None,
        },
        size,
    );
    made.create_view(&Default::default())
}

impl Cloth {
    fn new(lent: &Lent<'_>, ring: &RgbaImage) -> Self {
        let device = lent.device;
        let format = lent.picture.format();
        let kept = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Sparrow veil"),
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
            label: Some("Sparrow veil"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Sparrow veil"),
            source: wgpu::ShaderSource::Wgsl(CODE.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Sparrow veil"),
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
                entry_point: Some("veil"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let logo = include_bytes!("../../../kestrel/mod/icon/logo.png");
        let logo = image::load_from_memory(logo).map(|l| l.into_rgba8());
        let views = [
            kept.create_view(&Default::default()),
            texture(lent, ring),
            texture(lent, &logo.unwrap_or_else(|_| RgbaImage::new(1, 1))),
        ];
        let mut entries: Vec<_> = (0..).zip(&views)
            .map(|(binding, view)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: how.as_entire_binding(),
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Sparrow veil"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &entries,
        });
        Self {
            kept,
            pipe,
            group,
            how,
            full: false,
        }
    }
}

/// The pictures, made when they are needed first and again after the window's size changed.
fn cloth<'a>(own: &'a mut Option<Cloth>, lent: &Lent<'_>, ring: &RgbaImage) -> &'a mut Cloth {
    let fits = |c: &Cloth| {
        c.kept.size() == lent.picture.size() && c.kept.format() == lent.picture.format()
    };
    if !own.as_ref().is_some_and(fits) {
        *own = Some(Cloth::new(lent, ring));
    }
    own.as_mut().unwrap()
}

/// Remember the world as it is in this picture.
pub fn keep(own: &mut Option<Cloth>, lent: &mut Lent<'_>, ring: &RgbaImage) {
    let cloth = cloth(own, lent, ring);
    cloth.full = true;
    let from = lent.picture.as_image_copy();
    let to = cloth.kept.as_image_copy();
    lent.encoder
        .copy_texture_to_texture(from, to, cloth.kept.size());
}

pub fn draw(own: &mut Option<Cloth>, lent: &mut Lent<'_>, ring: &RgbaImage, veil: &Veil) {
    if veil.held <= 0. && veil.level <= 0. && veil.logo <= 0. {
        return;
    }
    let cloth = cloth(own, lent, ring);
    let linear = lent.picture.format().has_srgb_suffix();
    let smooth = |n: f32| n * n * (3. - 2. * n);
    // Without a picture of the world there is only the night.
    let held = if cloth.full { smooth(veil.held.clamp(0., 1.)) } else { 0. };
    let how = [
        held,
        veil.level,
        veil.clock,
        veil.logo,
        f32::from(u8::from(linear)),
        0.,
        0.,
        0.,
    ];
    let bytes: Vec<u8> = how.iter().flat_map(|n: &f32| n.to_ne_bytes()).collect();
    lent.queue.write_buffer(&cloth.how, 0, &bytes);
    let view = lent.picture.create_view(&Default::default());
    let mut pass = lent.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Sparrow veil"),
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
    pass.set_pipeline(&cloth.pipe);
    pass.set_bind_group(0, &cloth.group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_is_right() {
        let module = wgpu::naga::front::wgsl::parse_str(super::CODE);
        let module = module.map_err(|e| e.emit_to_string(super::CODE)).unwrap();
        let mut check = wgpu::naga::valid::Validator::new(Default::default(), Default::default());
        check.validate(&module).unwrap();
    }
}
