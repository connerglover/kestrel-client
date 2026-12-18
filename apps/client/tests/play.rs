//! Authored packet transcripts, never a stock session or paired evidence.
#[path = "play/actors.rs"]
mod actors;
#[path = "play/foliage.rs"]
mod foliage;
#[path = "play/glass.rs"]
mod glass;
#[path = "play/ice.rs"]
mod ice;
#[path = "play/materials.rs"]
mod materials;
#[path = "play/offer_invalid.rs"]
mod offer_invalid;
#[path = "play/offer_order.rs"]
mod offer_order;
#[path = "play/offer_queue.rs"]
mod offer_queue;
#[path = "play/online.rs"]
mod online;
#[path = "play/sky_invalid.rs"]
mod sky_invalid;
#[path = "play/sky_time.rs"]
mod sky_time;
#[path = "play/sky_weather.rs"]
mod sky_weather;
#[path = "play/suspension.rs"]
mod suspension;
use flate2::{Compression, write::ZlibEncoder};
use kestrel_client::{
    Error,
    play::{Event, Session},
};
use kestrel_protocol::framing::Framing;
use kestrel_scene::{
    Palette,
    gpu::Camera,
    session::{self, Budget, Frame, Scene},
};
use kestrel_studio::{
    capture::{self, Offscreen},
    paint::Canvas,
};
use std::io::Write;

const JOIN: &[u8] = b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
const BYE: &[u8] = b"\x40\x02{}";
const POS: [i32; 3] = [-9, 4, 15];

fn sized(mut n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    while n >= 128 {
        v.push(n as u8 | 128);
        n >>= 7;
    }
    v.push(n as u8);
    v
}
fn frame(body: &[u8]) -> Vec<u8> {
    [sized(body.len()), body.to_vec()].concat()
}
fn zipped(body: &[u8]) -> Vec<u8> {
    let mut writer = ZlibEncoder::new(Vec::new(), Compression::fast());
    writer.write_all(body).unwrap();
    frame(&[sized(body.len()), writer.finish().unwrap()].concat())
}
fn packed(pos: [i32; 3]) -> [u8; 8] {
    let [x, y, z] = pos.map(|v| v as u64);
    ((x << 38) | (y << 26) | (z & 0x3ff_ffff)).to_be_bytes()
}
fn correction(feet: [f64; 3], yaw: f32, flags: u8) -> Vec<u8> {
    let mut v = vec![8];
    for x in feet {
        v.extend(x.to_be_bytes());
    }
    v.extend(yaw.to_be_bytes());
    v.extend(0f32.to_be_bytes());
    v.push(flags);
    v
}

fn bulk() -> Vec<u8> {
    let mut v = vec![0x26, 1, 2];
    for z in [0i32, 1] {
        v.extend((-1i32).to_be_bytes());
        v.extend(z.to_be_bytes());
        v.extend(1u16.to_be_bytes());
    }
    // The second column illuminates the first across the +Z boundary.
    for i in 0..2 {
        let mut section = vec![0; 12288 + 256];
        if i == 0 {
            section[2 * (7 + 15 * 16 + 4 * 256)] = 16;
        } else {
            section[10240..12288].fill(255);
        }
        section[12288..].fill(i + 1);
        v.extend(section);
    }
    v
}

fn object(z: i32) -> Vec<u8> {
    let mut v = vec![0x0e, 9, 70];
    for coord in [-272i32, 128, z * 32] {
        v.extend(coord.to_be_bytes());
    }
    v.extend([0; 2]);
    // Block 2, metadata 3. The material resolver expects legacy state 35.
    v.extend(0x3002i32.to_be_bytes());
    v.extend([0; 6]);
    v
}

fn animal(id: u8, kind: u8, z: i32) -> Vec<u8> {
    let mut body = vec![0x0f, id, kind];
    for fixed in [-272i32, 118, z * 32] {
        body.extend(fixed.to_be_bytes());
    }
    body.extend([0; 9]); // three angles, three velocity components
    body.push(127);
    body
}

fn material(id: u16) -> Option<u8> {
    match id {
        16 => Some(1),
        35 => Some(2),
        _ => None,
    }
}

fn write_tile(base: &std::path::Path, key: &str, colors: &[[u8; 3]]) {
    let path = base
        .join("assets/minecraft/textures")
        .join(key)
        .with_extension("png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut png = png::Encoder::new(
        std::fs::File::create(path).unwrap(),
        16,
        16 * colors.len() as u32,
    );
    png.set_color(png::ColorType::Rgb);
    let pixels: Vec<u8> = colors.iter().flat_map(|rgb| rgb.repeat(256)).collect();
    let mut writer = png.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
}

struct Harness {
    gpu: Offscreen,
    scene: Scene,
    number: u64,
    palette: Palette,
    camera: Camera,
}

impl Harness {
    fn new(srgb: bool) -> Self {
        let mut palette = [[0; 4]; 256];
        palette[1] = [255, 0, 0, 255];
        palette[2] = [0, 255, 0, 255];
        palette[255] = [255, 0, 255, 255];
        Self::with_palette(srgb, palette)
    }

    fn with_palette(srgb: bool, palette: Palette) -> Self {
        let gpu = Offscreen::rgba8(srgb).unwrap();
        let format = if srgb {
            capture::FORMAT
        } else {
            capture::FORMAT.remove_srgb_suffix()
        };
        let scene = Scene::new(gpu.device(), format, 32, palette);
        Self {
            gpu,
            scene,
            palette,
            number: 0,
            camera: Camera {
                eye: [-8.5, 4.5, 20.],
                yaw: 0.,
                pitch: 0.,
                fov_y: 1.,
                near: 0.05,
                far: 128.,
            },
        }
    }

    fn publish(&mut self, s: &mut Session) {
        let p = s
            .publish(&mut self.scene, 32, material, &self.palette)
            .unwrap();
        assert_eq!(
            (
                p.pending,
                p.unmapped_cells,
                p.unmapped_objects,
                p.unsupported_objects
            ),
            (0, 0, 0, 0)
        );
    }

    fn frame(&mut self, bytes: u64) -> ([u8; 4], session::Metrics) {
        let mut canvas = Canvas::new();
        canvas.reset(65, 65);
        let epoch = self.scene.epoch();
        self.number += 1;
        let mut result = None;
        let (pixels, _) = self
            .gpu
            .readback_with(&canvas, |q, e, t, _| {
                result = Some(
                    self.scene
                        .render(
                            q,
                            e,
                            Frame {
                                epoch: &epoch,
                                number: self.number,
                                target: t,
                                camera: self.camera,
                                budget: Budget { regions: 8, bytes },
                            },
                        )
                        .unwrap(),
                );
                Ok(true)
            })
            .unwrap();
        let offset = 4 * (32 * 65 + 32);
        (
            pixels[offset..offset + 4].try_into().unwrap(),
            result.unwrap(),
        )
    }

    fn center(&mut self) -> [u8; 4] {
        for _ in 0..150 {
            let (center, m) = self.frame(4 << 20);
            if m.pending == 0 {
                return center;
            }
        }
        panic!("unsettled");
    }
}

fn one(s: &mut Session, h: &mut Harness, body: &[u8]) -> Event {
    let bytes = zipped(body);
    let mut input = bytes.as_slice();
    let result = s.receive(&mut h.scene, &mut input).unwrap();
    assert!(input.is_empty());
    result
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_actor_and_block_share_one_epoch_and_upload_budget() {
    let mut h = Harness::new(true);
    let empty = h.center();
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    one(&mut play, &mut h, JOIN);
    one(&mut play, &mut h, &bulk());
    h.publish(&mut play);
    let wall = h.center();
    assert_ne!(wall, empty);
    one(&mut play, &mut h, &animal(8, 91, 17));
    one(&mut play, &mut h, &object(18));
    h.publish(&mut play);
    let (hidden, m) = h.frame(31);
    assert_eq!((hidden, m.deferred_bytes, m.uploaded), (wall, 32, 0));
    let (green, m) = h.frame(32);
    assert_eq!((m.geometry.draws, m.uploaded), (3, 32));
    assert!(green[1] > 100 && green[0] == 0 && green[2] == 0);
    // A packet with the same numeric kind in the mob namespace must
    // never get a falling-block instance, even with a matching entity ID.
    one(&mut play, &mut h, &[0x13, 1, 9]);
    one(&mut play, &mut h, &animal(9, 70, 18));
    let progress = play
        .publish(&mut h.scene, 32, material, &h.palette)
        .unwrap();
    assert_eq!(progress.unsupported_objects, 1);
    let (sheep, m) = h.frame(16);
    assert_eq!((m.geometry.draws, m.uploaded), (2, 16));
    assert!(![green, wall, empty].contains(&sheep));
    assert_eq!(h.frame(16).1.uploaded, 0);
    // ID collisions close the session rather than replacing a live actor.
    let epoch = h.scene.epoch();
    assert_eq!(
        play.receive(&mut h.scene, &mut zipped(&object(18)).as_slice()),
        Err(Error::Phase)
    );
    assert!(!h.scene.is_current(&epoch));
    assert_eq!(h.center(), empty);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    one(&mut play, &mut h, JOIN);
    assert_eq!(
        play.receive(&mut h.scene, &mut zipped(&animal(66, 90, 17)).as_slice()),
        Err(Error::Phase)
    );
    assert_eq!(h.center(), empty);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_ordered_stream_terrain_objects_and_reconnect() {
    for srgb in [true, false] {
        let mut h = Harness::new(srgb);
        let empty = h.center();
        let mut first = None;
        for _ in 0..2 {
            let mut session = Session::new(&mut h.scene, Framing::default());
            let epoch = h.scene.epoch();
            let start = [
                frame(JOIN),
                frame(&[0x46, 0]),
                zipped(&[&[5][..], &packed([7, 50, 20])].concat()),
                zipped(&correction([-8.5, 3., 20.], 180., 0)),
                zipped(&bulk()),
            ]
            .concat();
            let mut input = start.as_slice();
            let mut receive = || session.receive(&mut h.scene, &mut input).unwrap();
            assert!(matches!(receive(),Event::Join(j) if j.dimension==0 && j.entity_id==66));
            assert_eq!(receive(), Event::Compression);
            assert_eq!(receive(), Event::Spawn);
            assert_eq!(receive(), Event::Correction);
            assert_eq!(receive(), Event::Terrain);
            assert!(input.is_empty());
            assert_eq!(session.spawn_marker(), Some([7, 50, 20]));
            assert_eq!(session.view().state(POS), Some(16));
            assert_eq!(session.view().biome(-9, 16), Some(2));
            h.camera = session.camera(1.5, 1., 128.).unwrap();
            assert_eq!(h.camera.eye, [-8.5, 4.5, 20.]);
            h.publish(&mut session);
            let red = h.center();
            assert!(red[0] > 100 && red[1] == 0 && red[2] == 0, "{red:?}");
            assert_eq!(*first.get_or_insert(red), red);
            // A moving block behind the terrain must be occluded by it.
            assert_eq!(one(&mut session, &mut h, &object(12)), Event::Object);
            h.publish(&mut session);
            let (occluded, metrics) = h.frame(16);
            assert_eq!(occluded, red);
            assert_eq!(metrics.uploaded, 16);
            assert_eq!(metrics.geometry.draws, 2);
            assert_eq!(h.frame(16).1.uploaded, 0);
            // Server moves the block into view. No stale transforms under pressure.
            assert_eq!(
                one(&mut session, &mut h, &[0x15, 9, 0, 0, 96, 1]),
                Event::Object
            );
            h.publish(&mut session);
            let (stone, deferred) = h.frame(15);
            assert_eq!(stone, red);
            assert_eq!((deferred.pending, deferred.deferred_bytes), (1, 16));
            assert_eq!(h.frame(16).1.uploaded, 16);
            assert_eq!(
                one(&mut session, &mut h, &[0x15, 9, 0, 0, 64, 1]),
                Event::Object
            );
            h.publish(&mut session);
            let green = h.center();
            assert!(
                green[0] == 0 && green[1] > 100 && green[2] == 0,
                "{green:?}"
            );
            assert_eq!(one(&mut session, &mut h, &[0x13, 1, 9]), Event::Object);
            h.publish(&mut session);
            assert_eq!(h.center(), red);
            let clear = [&[0x23][..], &packed(POS), &[0]].concat();
            assert_eq!(one(&mut session, &mut h, &clear), Event::Terrain);
            h.publish(&mut session);
            assert_eq!(h.center(), empty);
            // Duplicate records must be applied in order.
            let changes = [
                &[0x22][..],
                &(-1i32).to_be_bytes(),
                &[0, 0, 0, 0, 2, 0x7f, 4, 35, 0x7f, 4, 16],
            ]
            .concat();
            assert_eq!(one(&mut session, &mut h, &changes), Event::Terrain);
            h.publish(&mut session);
            assert_eq!(h.center(), red);
            one(&mut session, &mut h, &correction([0.; 3], 180., 31));
            h.camera = session.camera(1.5, 1., 128.).unwrap();
            assert_eq!(h.center(), empty);
            one(&mut session, &mut h, &correction([0.; 3], -180., 31));
            h.camera = session.camera(1.5, 1., 128.).unwrap();
            assert_eq!(h.center(), red);
            one(&mut session, &mut h, &object(17));
            h.publish(&mut session);
            assert_eq!(h.center(), green);
            assert_eq!(one(&mut session, &mut h, BYE), Event::Disconnect);
            assert!(!h.scene.is_current(&epoch));
            assert_eq!(session.pose(), None);
            assert_eq!(session.view().state(POS), None);
            assert_eq!(
                session.receive(&mut h.scene, &mut &[][..]),
                Err(Error::Closed)
            );
            assert_eq!(h.center(), empty);
        }
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_invalid_transition_never_reuses_previous_world() {
    let mut h = Harness::new(true);
    let mut old = Session::new(&mut h.scene, Framing::default());
    let mut current = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    let epoch = h.scene.epoch();
    assert_eq!(
        old.close(&mut h.scene),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    assert!(h.scene.is_current(&epoch));
    one(&mut current, &mut h, JOIN);
    one(&mut current, &mut h, &bulk());
    one(&mut current, &mut h, &correction([4.; 3], 0., 0));
    assert_eq!(one(&mut current, &mut h, &[0, 33]), Event::KeepAlive(33));
    assert_eq!(
        one(
            &mut current,
            &mut h,
            b"\x07\xff\xff\xff\xff\x01\0\x07default"
        ),
        Event::Respawn
    );
    assert_eq!(current.dimension(), Some(-1));
    assert_eq!(current.pose(), None);
    assert_eq!(current.view().state(POS), None);
    assert!(!h.scene.is_current(&epoch));
    assert!(
        current
            .receive(&mut h.scene, &mut zipped(&bulk()).as_slice())
            .is_err()
    );
    assert_eq!(current.dimension(), None);
    let mut new = Session::new(&mut h.scene, Framing::default());
    assert_eq!(
        new.receive(&mut h.scene, &mut frame(&bulk()).as_slice()),
        Err(Error::Phase)
    );
    assert_eq!(
        new.receive(&mut h.scene, &mut frame(JOIN).as_slice()),
        Err(Error::Closed)
    );
}
