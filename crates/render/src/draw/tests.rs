use super::*;
use crate::camera::View;
use kestrel_scene::readback::Target;

const SIZE: [u32; 2] = [320, 200];
/// What windows use, unlike this renderer's own textures.
const WINDOW: g::TextureFormat = g::TextureFormat::Bgra8Unorm;

fn gpu() -> (g::Device, g::Queue) {
    let instance = g::Instance::new(g::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions {
        power_preference: g::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    // The game asks for no more than this.
    let limits = g::Limits::downlevel_defaults().using_resolution(adapter.limits());
    pollster::block_on(adapter.request_device(&g::DeviceDescriptor {
        required_limits: limits,
        ..Default::default()
    }))
    .unwrap()
}

/// A stone floor at y 64 with a pillar, seen from the north.
struct Yard {
    device: g::Device,
    queue: g::Queue,
    r: Renderer,
    mesh: g::Buffer,
    count: u32,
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
        let (device, queue) = gpu();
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
        }
    }
    fn picture(&mut self, preset: &str, sun: [f32; 3]) -> Vec<u8> {
        let pack = Pack::shipped();
        self.r
            .set(&pack.settings.resolve(preset, &Values::new()).unwrap());
        let mut out = Vec::new();
        for i in 0..6 {
            let mesh = |surface| Mesh {
                surface,
                vertices: &self.mesh,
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
    for preset in &Pack::shipped().settings.presets {
        let p = yard.picture(&preset.id, sun);
        let (left, right) = (at(&p, 0.34, 0.56), at(&p, 0.66, 0.56));
        assert!(
            right > 40.,
            "{}: the ground is too dark, {right}",
            preset.id
        );
        let shadows = !["potato", "competitive"].contains(&&*preset.id);
        assert_eq!(
            left < right * 0.75,
            shadows,
            "{}: {left} {right}",
            preset.id
        );
        // The sky is blue.
        let k = (10 * 320 + 20) * 4;
        assert!(p[k + 2] > p[k], "{}: {:?}", preset.id, &p[k..k + 4]);
        if preset.id == "competitive" {
            // Fullbright shows the texture's own color everywhere, day and night.
            assert!((at(&p, 0.5, 0.9) - 150.).abs() < 6., "{}", at(&p, 0.5, 0.9));
            let night = yard.picture(&preset.id, [0., -1., 0.]);
            assert!((at(&night, 0.5, 0.9) - 150.).abs() < 6.);
        }
    }
    let day = yard.picture("photoreal", sun);
    let night = yard.picture("photoreal", [0.3, -0.9, 0.]);
    assert!(at(&night, 0.6, 0.9) < at(&day, 0.6, 0.9) * 0.7);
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
    let p = yard.picture("balanced", [0., 1., 0.]);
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
        yard.picture("balanced", sun)
    };
    let solid = show([220, 20, 20, 255], 2., noon);
    let night = show([220, 20, 20, 255], 2., [0., -1., 0.]);
    let behind = show([220, 20, 20, 255], 100., noon);
    let thin = show([110, 0, 0, 128], 2., noon);
    let empty = show([0; 4], 1000., noon);
    assert!(red(&solid) > 80, "{}", red(&solid));
    assert!(at(&night, 0.5, 0.9) < at(&solid, 0.5, 0.9) * 0.7);
    assert!(red(&behind).abs() < 12, "{}", red(&behind));
    assert!(red(&thin) > 25, "{}", red(&thin));
    assert!(red(&empty).abs() < 12, "{}", red(&empty));
}

#[test]
fn rain_grays_the_sky_and_hides_the_sun() {
    let mut yard = Yard::new();
    let sun = unit([-0.75, 0.6, 0.]);
    let dry = yard.picture("balanced", sun);
    yard.r.given(Given {
        rain: 1.,
        ..Default::default()
    });
    let wet = yard.picture("balanced", sun);
    let blue = |p: &[u8]| {
        let k = (10 * 320 + 20) * 4;
        i32::from(p[k + 2]) - i32::from(p[k])
    };
    assert!(blue(&wet) < blue(&dry) / 2, "{} {}", blue(&wet), blue(&dry));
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
        assert_eq!(yard.r.sun_view(sun).is_some(), place == Place::Overworld);
        at(&yard.picture("balanced", sun), 0.66, 0.6)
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
        yard.picture("balanced", sun)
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
        yard.picture("balanced", night)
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
    let mut yard = Yard::new();
    let noon = [0., 1., 0.];
    let before = yard.picture("competitive", noon);
    // The ground three blocks ahead, and somewhere out of sight.
    let mut show = |cell| {
        yard.r.given(Given {
            cracks: vec![(cell, 0)],
            ..Default::default()
        });
        yard.picture("competitive", noon)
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
