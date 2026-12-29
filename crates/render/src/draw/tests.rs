use super::*;
use crate::camera::View;
use kestrel_scene::readback::Target;

const SIZE: [u32; 2] = [320, 200];
/// What windows use, unlike this renderer's own textures.
const WINDOW: g::TextureFormat = g::TextureFormat::Bgra8Unorm;

fn gpu(full: bool) -> (g::Device, g::Queue) {
    let mut wanted = g::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        // As in the game. DirectX's compiler refuses some of these shaders.
        wanted.backends = g::Backends::VULKAN;
    }
    let instance = g::Instance::new(wanted);
    let adapter = pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions {
        power_preference: g::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    // Most tests ask for no more than an old card has.
    pollster::block_on(adapter.request_device(&crate::wants(&adapter, full))).unwrap()
}

/// A stone floor at y 64 with a pillar, seen from the north.
struct Yard {
    device: g::Device,
    queue: g::Queue,
    r: Renderer,
    mesh: g::Buffer,
    count: u32,
    corners: Vec<[f32; 10]>,
    /// Values that differ from the preset.
    changed: Values,
}
fn cube(out: &mut Vec<[f32; 10]>, a: [f32; 3], b: [f32; 3], code: f32) {
    for axis in 0..3 {
        for high in [false, true] {
            let corner = |u: usize, v: usize| {
                let mut p = [0.; 3];
                p[axis] = if high { b[axis] } else { a[axis] };
                let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
                p[i] = [a[i], b[i]][u];
                p[j] = [a[j], b[j]][v];
                let shade = [0.6, if high { 1. } else { 0.5 }, 0.8][axis];
                let zero = f32::from_bits(0);
                let [x, y, z] = p;
                [x, y, z, u as f32, v as f32, zero, shade, shade, shade, code]
            };
            for (u, v) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
                // Every side has to run the same way around as seen from outside.
                let (u, v) = if high { (u, v) } else { (v, u) };
                out.push(corner(u, v));
            }
        }
    }
}
impl Yard {
    fn new() -> Self {
        Self::sized(WORLD)
    }
    fn sized(world: [u32; 3]) -> Self {
        Self::on(gpu(false), world)
    }
    fn on((device, queue): (g::Device, g::Queue), world: [u32; 3]) -> Self {
        let tile = |depth| {
            let t = device.create_texture_with_data(
                &queue,
                &g::TextureDescriptor {
                    label: None,
                    size: g::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: depth,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: g::TextureDimension::D2,
                    format: PLAIN,
                    usage: g::TextureUsages::TEXTURE_BINDING,
                    texture_binding_view_dimension: None,
                    view_formats: &[],
                },
                Default::default(),
                &[150, 150, 150, 255].repeat(depth as usize),
            );
            t.create_view(&g::TextureViewDescriptor {
                dimension: Some(g::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let r = Renderer::sized(
            &device,
            &queue,
            WINDOW,
            Pack::shipped(),
            [tile(1), tile(1), tile(2)],
            vec![([0.6; 3], true); 256],
            [[0; 4]; 8],
            world,
        )
        .unwrap();
        let mut v = Vec::new();
        let open = -1. - 15.;
        cube(&mut v, [0., 63., 0.], [96., 64., 96.], open);
        cube(&mut v, [50., 64., 50.], [52., 70., 52.], open);
        for y in (0..256).step_by(16) {
            for i in 0..36 {
                let corner = [i % 6 * 16, y, i / 6 * 16];
                let cell = |k: usize| {
                    let at = [k % 16, k / 256, k / 16 % 16].map(|v| v as u32);
                    let [x, y, z]: [u32; 3] = std::array::from_fn(|a| corner[a] + at[a]);
                    let pillar = (50..52).contains(&x) && (50..52).contains(&z) && y < 70;
                    Cell {
                        id: u8::from(y < 64 || pillar),
                        sky: if y < 64 { 0 } else { 15 },
                        lamp: 0,
                    }
                };
                r.section(corner, &std::array::from_fn(cell));
            }
        }
        let mesh = device.create_buffer_init(&g::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&v),
            usage: g::BufferUsages::VERTEX,
        });
        Self {
            count: v.len() as u32,
            device,
            queue,
            r,
            mesh,
            corners: v,
            changed: Values::new(),
        }
    }
    /// Every surface in its own colors, without any light.
    fn bright() -> Self {
        let mut yard = Self::new();
        let set = [("fullbright", 1), ("adapt", 0), ("bloom", 0), ("fog", 0)];
        yard.changed = set.map(|(id, v)| (id.into(), v.into())).into();
        for (id, v) in [("tone", "Plain"), ("smoothing", "Off")] {
            yard.changed.insert(id.into(), v.into());
        }
        yard
    }
    fn picture(&mut self, preset: &str, sun: [f32; 3]) -> Vec<u8> {
        if !self
            .r
            .pack()
            .settings
            .presets
            .iter()
            .any(|p| p.id == preset)
        {
            let ids = ["enhanced", "fantasy", "photoreal"];
            let pack = ids.iter().find(|id| preset.starts_with(**id)).unwrap();
            self.r.set_pack(Pack::own(pack).unwrap()).unwrap();
        }
        let settings = &self.r.pack().settings;
        let mut values = settings.resolve(preset, &Values::new()).unwrap();
        values.append(&mut self.changed.clone());
        self.r.set(&values);
        let mut out = Vec::new();
        for i in 0..6 {
            let mesh = |surface| Mesh {
                surface,
                vertices: &self.mesh,
                base: 0,
                indices: None,
                count: self.count,
                offset: [0.; 3],
            };
            let meshes = [mesh(Surface::Block)];
            let scene = Scene {
                eye: Eye {
                    at: [51., 68., 40.],
                    yaw: 0.,
                    pitch: 15.,
                    view: View::First,
                    ..Default::default()
                },
                sun,
                fluid: None,
                origin: [0; 2],
                seconds: f64::from(i) / 60.,
                meshes: &meshes,
                hand: None,
                solid: &|_| false,
            };
            let target = Target::new(&self.device, WINDOW, SIZE).unwrap();
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let extras = self.r.draw(&mut encoder, &scene, SIZE);
            assert_eq!(extras.color.texture().format(), WINDOW);
            self.r.present(&mut encoder, target.view());
            // Without a graphics card this can take longer than reading waits.
            self.queue.submit([encoder.finish()]);
            self.device.poll(g::PollType::wait_indefinitely()).unwrap();
            let encoder = self.device.create_command_encoder(&Default::default());
            out = target.read(&self.queue, encoder).unwrap();
        }
        out
    }
}
/// Average brightness around a point of the picture.
fn at(picture: &[u8], x: f32, y: f32) -> f32 {
    let (x, y) = ((x * 320.) as usize, (y * 200.) as usize);
    let mut sum = 0.;
    for j in y - 2..=y + 2 {
        for i in x - 2..=x + 2 {
            let k = (j * 320 + i) * 4;
            sum += picture[k..k + 3].iter().map(|&v| f32::from(v)).sum::<f32>() / 3.;
        }
    }
    sum / 25.
}

#[test]
fn every_preset_draws_a_plausible_world() {
    let mut yard = Yard::new();
    // The sun is low in the west (-x), so the pillar's shadow falls to the east.
    // Facing south, east is on the left.
    let sun = unit([-0.75, 0.6, 0.]);
    let own = ["enhanced", "fantasy", "photoreal"].map(|id| Pack::own(id).unwrap());
    for preset in own.iter().flat_map(|p| &p.settings.presets) {
        let p = yard.picture(&preset.id, sun);
        let (left, right) = (at(&p, 0.34, 0.56), at(&p, 0.66, 0.56));
        assert!(
            right > 40.,
            "{}: the ground is too dark, {right}",
            preset.id
        );
        assert!(left < right * 0.75, "{}: {left} {right}", preset.id);
        // The sky is blue, at least between the clouds.
        let blue = p[..40 * 320 * 4].as_chunks::<4>().0.iter();
        let blue = blue.filter(|c| c[2] > c[0].saturating_add(15)).count();
        assert!(blue > 2000, "{}: {blue}", preset.id);
        if let Some(dir) = std::env::var_os("KESTREL_PICTURES") {
            let file = std::path::Path::new(&dir).join(format!("{}.png", preset.id));
            image::save_buffer(file, &p, 320, 200, image::ColorType::Rgba8).unwrap();
        }
    }
    let day = yard.picture("photoreal3", sun);
    let night = yard.picture("photoreal3", [0.3, -0.9, 0.]);
    assert!(at(&night, 0.6, 0.9) < at(&day, 0.6, 0.9) * 0.7);
    // Fullbright shows the texture's own color everywhere, day and night.
    let mut yard = Yard::bright();
    for sun in [sun, [0., -1., 0.]] {
        let p = yard.picture("usual", sun);
        assert!((at(&p, 0.5, 0.9) - 150.).abs() < 6., "{}", at(&p, 0.5, 0.9));
    }
}

#[test]
fn a_broken_pack_says_why_and_changes_nothing() {
    let mut yard = Yard::new();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("pack.json"),
        include_str!("../../../../shaders/kestrel/pack.json"),
    )
    .unwrap();
    std::fs::write(dir.path().join("air.wgsl"), "fn nonsense(").unwrap();
    let broken = Pack::open(dir.path()).unwrap();
    assert!(yard.r.set_pack(broken).is_err());
    let p = yard.picture("usual", [0., 1., 0.]);
    assert!(at(&p, 0.6, 0.9) > 40.);
}

/// Block numbers in the loaded volume, straight from the graphics card.
fn cells(yard: &Yard) -> Vec<u8> {
    let [w, h, d] = yard.r.world;
    let size = u64::from(w) * u64::from(h) * u64::from(d);
    let buffer = yard.device.create_buffer(&g::BufferDescriptor {
        label: None,
        size,
        usage: g::BufferUsages::COPY_DST | g::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = yard.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        yard.r.cells.as_image_copy(),
        g::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
        },
        yard.r.cells.size(),
    );
    yard.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(g::MapMode::Read, |r| r.unwrap());
    yard.device.poll(g::PollType::wait_indefinitely()).unwrap();
    buffer.slice(..).get_mapped_range().unwrap().to_vec()
}

#[test]
fn moving_the_loaded_part_keeps_what_still_fits() {
    let mut yard = Yard::sized([256; 3]);
    let find = |all: &[u8]| {
        let at = |x: usize, y: usize, z: usize| all[(z * 256 + y) * 256 + x];
        [at(50, 66, 50), at(34, 66, 50), at(34, 66, 34)]
    };
    assert_eq!(find(&cells(&yard)), [1, 0, 0]);
    yard.r.shift([16, 0]);
    assert_eq!(find(&cells(&yard)), [0, 1, 0]);
    yard.r.shift([0, 16]);
    assert_eq!(find(&cells(&yard)), [0, 0, 1]);
}

/// A picture that is one color everywhere, as the game would hand it over.
fn plain(yard: &Yard, format: g::TextureFormat, data: &[u8]) -> g::TextureView {
    let size = g::Extent3d {
        width: SIZE[0],
        height: SIZE[1],
        depth_or_array_layers: 1,
    };
    let texture = yard.device.create_texture_with_data(
        &yard.queue,
        &g::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format,
            usage: g::TextureUsages::TEXTURE_BINDING,
            texture_binding_view_dimension: None,
            view_formats: &[],
        },
        Default::default(),
        &data.repeat((SIZE[0] * SIZE[1]) as usize),
    );
    texture.create_view(&Default::default())
}

#[test]
fn things_the_game_drew_are_hidden_lit_and_blended() {
    let mut yard = Yard::new();
    let noon = [0., 1., 0.];
    let red = |p: &[u8]| {
        let k = (180 * 320 + 160) * 4;
        i32::from(p[k]) - i32::from(p[k + 1])
    };
    let mut show = |color: [u8; 4], far: f32, sun| {
        let made = plain(&yard, PLAIN, &color);
        let reach = plain(&yard, g::TextureFormat::R32Float, &far.to_ne_bytes());
        yard.r.given(Given {
            things: Some([made, reach]),
            ..Default::default()
        });
        yard.picture("usual", sun)
    };
    let solid = show([220, 20, 20, 255], 2., noon);
    let night = show([220, 20, 20, 255], 2., [0., -1., 0.]);
    let behind = show([220, 20, 20, 255], 100., noon);
    let thin = show([110, 0, 0, 128], 2., noon);
    let empty = show([0; 4], 1000., noon);
    assert!(red(&solid) > 80, "{}", red(&solid));
    assert!(at(&night, 0.5, 0.9) < at(&solid, 0.5, 0.9) * 0.7);
    assert!(red(&behind) < 12, "{}", red(&behind));
    assert!(red(&thin) > 25, "{}", red(&thin));
    assert!(red(&empty) < 12, "{}", red(&empty));
}

#[test]
fn rain_grays_the_sky_and_hides_the_sun() {
    let mut yard = Yard::new();
    let sun = unit([-0.75, 0.6, 0.]);
    let dry = yard.picture("usual", sun);
    yard.r.given(Given {
        rain: 1.,
        ..Default::default()
    });
    let start = yard.picture("usual", sun);
    yard.r.weather = None;
    let wet = yard.picture("usual", sun);
    let blue = |p: &[u8]| {
        let k = (10 * 320 + 20) * 4;
        i32::from(p[k + 2]) - i32::from(p[k])
    };
    assert!(blue(&wet) < blue(&dry) / 2, "{} {}", blue(&wet), blue(&dry));
    // Clouds take their time to form.
    assert!(blue(&start) > blue(&dry) * 3 / 4, "{}", blue(&start));
    // Without the sun, the pillar's shadow is as bright as the rest.
    let (left, right) = (at(&wet, 0.34, 0.56), at(&wet, 0.66, 0.56));
    assert!(left > right * 0.85, "{left} {right}");
}

#[test]
fn things_the_game_drew_cast_shadows() {
    let mut yard = Yard::new();
    let sun = unit([-0.4, 0.8, 0.]);
    let camera = Camera::new(
        &Eye {
            at: [51., 68., 40.],
            pitch: 15.,
            ..Default::default()
        },
        Lens {
            fov: 70.,
            hand_fov: 70.,
            bobbing: 0.,
            distance: 4.,
            shoulder: 0.,
        },
        1.6,
        &|_| false,
    );
    let mut show = |far: Option<f32>, place| {
        let casts = far.map(|f| plain(&yard, g::TextureFormat::R32Float, &f.to_ne_bytes()));
        yard.r.given(Given {
            camera: Some(camera),
            casts,
            place,
            ..Default::default()
        });
        assert_eq!(yard.r.sun_view(sun).is_some(), place != Place::Nether);
        at(&yard.picture("usual", sun), 0.66, 0.6)
    };
    let open = show(None, Place::Overworld);
    // Something right in front of the sun, then nothing at all.
    let covered = show(Some(0.1), Place::Overworld);
    let empty = show(Some(1.), Place::Overworld);
    assert!(covered < open * 0.75, "{covered} {open}");
    assert!((empty - open).abs() < 4., "{empty} {open}");
    show(None, Place::End);
}

#[test]
fn the_hand_is_in_front_and_lit() {
    let mut yard = Yard::new();
    let mut show = |sun, far: f32| {
        let part = |color: [u8; 4], far: f32| {
            [
                plain(&yard, PLAIN, &color),
                plain(&yard, g::TextureFormat::R32Float, &far.to_ne_bytes()),
            ]
        };
        yard.r.given(Given {
            // Something see-through of the world's must not cover the hand.
            things: Some(part([0, 0, 100, 128], 2.)),
            hand: Some((part([200, 200, 200, 255], far), [1., 1.6])),
            ..Default::default()
        });
        yard.picture("usual", sun)
    };
    let day = show([0., 1., 0.], 0.7);
    let night = show([0., -1., 0.], 0.7);
    let k = (100 * 320 + 160) * 4;
    assert!(day[k] > 60, "{:?}", &day[k..k + 3]);
    assert!(day[k + 2].abs_diff(day[k]) < 40, "{:?}", &day[k..k + 3]);
    assert!(at(&night, 0.5, 0.5) < at(&day, 0.5, 0.5) * 0.8);
}

#[test]
fn places_and_effects_change_the_light() {
    let mut yard = Yard::new();
    let night = [0., -1., 0.];
    let mut show = |given: Given| {
        yard.r.given(given);
        yard.picture("usual", night)
    };
    let sky = |p: &[u8]| {
        let k = (10 * 320 + 20) * 4;
        [p[k], p[k + 1], p[k + 2]]
    };
    let plain = show(Given::default());
    let nether = show(Given {
        place: Place::Nether,
        ..Default::default()
    });
    let [r, g, b] = sky(&nether);
    assert!(r > g && r > b, "{r} {g} {b}");
    assert!(at(&nether, 0.6, 0.9) > 15.);
    let end = show(Given {
        place: Place::End,
        ..Default::default()
    });
    assert!(at(&end, 0.6, 0.9) > 15.);
    let sight = show(Given {
        night_sight: 1.,
        ..Default::default()
    });
    assert!(at(&sight, 0.6, 0.9) > at(&plain, 0.6, 0.9) * 1.2);
    let blind = show(Given {
        blind: 5.,
        ..Default::default()
    });
    assert!(at(&blind, 0.5, 0.5) < 6., "{}", at(&blind, 0.5, 0.5));
}

#[test]
fn cracks_show_on_their_block_only() {
    let mut yard = Yard::bright();
    let noon = [0., 1., 0.];
    let before = yard.picture("usual", noon);
    // The ground three blocks ahead, and somewhere out of sight.
    let mut show = |cell| {
        yard.r.given(Given {
            cracks: vec![(cell, 0)],
            ..Default::default()
        });
        yard.picture("usual", noon)
    };
    let changed = |p: &[u8]| {
        p.iter()
            .zip(&before)
            .filter(|(a, b)| a.abs_diff(**b) > 20)
            .count()
    };
    let near = changed(&show([51, 63, 46]));
    let away = changed(&show([51, 63, 20]));
    assert!(near > 300 && near < 60_000, "{near}");
    assert_eq!(away, 0);
}

/// A pack with one more file and some passes of its own.
fn with_steps(more: &str, shader: &str) -> (tempfile::TempDir, Result<Pack, String>) {
    let dir = tempfile::tempdir().unwrap();
    let usual = include_str!("../../../../shaders/kestrel/pack.json");
    let changed = usual.replacen('{', &format!("{{{more},"), 1);
    std::fs::write(dir.path().join("pack.json"), changed).unwrap();
    std::fs::write(dir.path().join("own.wgsl"), shader).unwrap();
    let file = dir.path().join("dye.png");
    image::save_buffer(file, &[255, 0, 0, 255], 1, 1, image::ColorType::Rgba8).unwrap();
    let pack = Pack::open(dir.path());
    (dir, pack)
}

#[test]
fn packs_add_passes_and_pictures_of_their_own() {
    let mut yard = Yard::new();
    let shader = "
struct Out { @location(0) c: vec4f }
@fragment fn main(@builtin(position) at: vec4f) -> Out {
  let was = textureLoad(scene, vec2i(at.xy), 0);
  let near = step(textureLoad(depth, vec2i(at.xy), 0), 0.99999);
  let frames = textureLoad(count, vec2i(0), 0).r;
  return Out(mix(was, textureLoad(dye, vec2i(0), 0), near * step(2.5, frames)));
}";
    let pass = |name: &str, extra: &str| {
        format!(r#"{{"name": "{name}", "after": "finish", "file": "own.wgsl"{extra}}}"#)
    };
    // One file for each pass, since each reads other pictures.
    let (dir, _) = with_steps("\"presets\": []", shader);
    let more = "@fragment fn main() -> @location(0) vec4f {
        return textureLoad(count, vec2i(0), 0) + 1.;
    }";
    std::fs::write(dir.path().join("count.wgsl"), more).unwrap();
    let text = include_str!("../../../../shaders/kestrel/pack.json").replacen(
        '{',
        r#"{"textures": {"dye": {"file": "dye.png"}}, "passes": [
            {"name": "count", "file": "count.wgsl", "after": "surface", "size": 0.1},
            {"name": "tint", "file": "own.wgsl", "after": "finish",
             "reads": ["scene", "depth"], "replaces": true}],"#,
        1,
    );
    std::fs::write(dir.path().join("pack.json"), text).unwrap();
    yard.r.set_pack(Pack::open(dir.path()).unwrap()).unwrap();
    let p = yard.picture("usual", [0., 1., 0.]);
    let k = (180 * 320 + 160) * 4;
    // The passes counted frames across frames, then dyed the ground but not the sky.
    assert_eq!(&p[k..k + 3], &[255, 0, 0]);
    assert!(p[(5 * 320 + 20) * 4 + 2] > 60);

    for (more, says) in [
        (pass("scene_x", r#", "reads": ["nothing"]"#), "can't read"),
        (pass("Bad", ""), "can't be the name"),
        (pass("big", r#", "size": 9"#), "size"),
        (pass("up", "").replace("own.wgsl", "../own.wgsl"), "folder"),
        (
            pass("same", "") + "," + &pass("same", ""),
            "can't be the name",
        ),
    ] {
        let (_dir, pack) = with_steps(&format!(r#""passes": [{more}]"#), shader);
        let problem = pack.unwrap_err();
        assert!(problem.contains(says), "{problem}");
    }
}

#[test]
fn small_lights_shine_where_they_point() {
    let mut yard = Yard::new();
    let mut show = |lights| {
        yard.r.given(Given {
            lights,
            ..Default::default()
        });
        let p = yard.picture("usual", [0.3, -0.9, 0.]);
        let k = (150 * 320 + 160) * 4;
        i32::from(p[k]) - i32::from(p[k + 2])
    };
    let light = |toward| Light {
        at: [51., 65.5, 44.],
        reach: 10.,
        color: [6., 0.2, 0.2],
        toward,
    };
    let dark = show(Vec::new());
    let around = show(vec![light([0.; 3])]);
    let down = show(vec![light([0., -1., 0.])]);
    let up = show(vec![light([0., 1., 0.])]);
    assert!(around > dark + 30, "{around} {dark}");
    assert!(down > dark + 30, "{down} {dark}");
    assert!((up - dark).abs() < 6, "{up} {dark}");
    // More than there is room for does no harm.
    show(vec![light([0.; 3]); LIGHTS + 5]);
}

#[test]
fn hardware_rays_find_the_same_world() {
    let (device, queue) = gpu(true);
    let Some(mut tracer) = crate::Tracer::new(&device, &queue) else {
        println!("This card doesn't trace rays.");
        return;
    };
    let mut yard = Yard::on((device, queue), WORLD);
    let sides = yard.corners.as_chunks::<6>().0;
    let four: Vec<_> = sides
        .iter()
        .flat_map(|s| [s[0], s[1], s[2], s[5]])
        .collect();
    let quad = crate::Quad::new(0, 0., [1.; 3], [0., 1., 0.], [1., 0.], [[0.5; 2]; 4]);
    let buffer = |contents: &[u8], usage| {
        let usage = usage | g::BufferUsages::BLAS_INPUT;
        let label = None;
        yard.device
            .create_buffer_init(&g::util::BufferInitDescriptor {
                label,
                contents,
                usage,
            })
    };
    let vertices = buffer(bytemuck::cast_slice(&four), g::BufferUsages::VERTEX);
    let order: Vec<u32> = (0..sides.len() as u32)
        .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i))
        .collect();
    let indices = buffer(bytemuck::cast_slice(&order), g::BufferUsages::INDEX);
    let count = sides.len();
    let list = vec![quad; count];
    let sun = unit([-0.75, 0.6, 0.]);
    let seen = |yard: &mut Yard, tracer: &mut crate::Tracer| {
        let mut encoder = yard.device.create_command_encoder(&Default::default());
        let rays = tracer.ready(&mut encoder, &indices, [0; 2]);
        yard.queue.submit([encoder.finish()]);
        yard.r.given(Given {
            rays: Some(rays),
            ..Default::default()
        });
        let p = yard.picture("photoreal3", sun);
        (at(&p, 0.34, 0.56), at(&p, 0.66, 0.56))
    };
    // Without shapes there is nothing to throw a shadow.
    let (left, right) = seen(&mut yard, &mut tracer);
    assert!(left > right * 0.8, "{left} {right}");
    let id = tracer
        .add(
            [0; 3],
            (&vertices, 0),
            40,
            &list,
            false,
            crate::Reached::Solid,
        )
        .unwrap();
    let (solid, right) = seen(&mut yard, &mut tracer);
    assert!(right > 40. && solid < right * 0.75, "{solid} {right}");
    tracer.remove(id);
    // Glass takes some of the light, and fire none.
    let list = vec![quad.clear(); count];
    let kind = crate::Reached::Clear;
    let id = tracer
        .add([0; 3], (&vertices, 0), 40, &list, true, kind)
        .unwrap();
    let (left, right) = seen(&mut yard, &mut tracer);
    assert!(
        left > solid * 1.1 && left < right * 0.95,
        "{solid} {left} {right}"
    );
    tracer.remove(id);
    let (left, right) = seen(&mut yard, &mut tracer);
    assert!(left > right * 0.8, "{left} {right}");
}
