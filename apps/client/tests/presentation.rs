//! Authored protocol payloads only. No live server or game assets.
use kestrel_client::{Error, View};
use kestrel_protocol::column::decode;
use kestrel_scene::{
    gpu::Camera,
    lighting::{Light, Section},
    session::{self, Frame, Scene},
};
use kestrel_studio::{
    capture::{self, Offscreen},
    paint::Canvas,
};

fn fixture(x: i32, z: i32, full: bool, mask: u16, marker: u16, sky: u8) -> Vec<u8> {
    // One section or a zero-length unload. Marker is at x=7, y=4, z=15.
    let mut buf = x.to_be_bytes().to_vec();
    buf.extend(z.to_be_bytes());
    buf.push(u8::from(full));
    buf.extend(mask.to_be_bytes());
    if mask == 0 {
        buf.push(0);
        return buf;
    }
    assert_eq!(mask.count_ones(), 1);
    buf.extend([0x80, if full { 98 } else { 96 }]);
    let mut data = vec![0; 12288];
    let i = 2 * (7 + 15 * 16 + 4 * 256);
    data[i..i + 2].copy_from_slice(&marker.to_le_bytes());
    data[10240..].fill(sky * 17);
    buf.extend(data);
    if full {
        buf.extend(0..=255);
    }
    buf
}

#[test]
fn invalid_light_cannot_bleed_into_the_other_channel() {
    for (block, sky) in [(16, 0), (0, 16)] {
        assert!(Section::from_samples(|_| Light { sky, block }).is_none());
    }
}

fn center(gpu: &mut Offscreen, scene: &mut Scene, number: &mut u64) -> [u8; 4] {
    let mut canvas = Canvas::new();
    canvas.reset(65, 65);
    let epoch = scene.epoch();
    let camera = Camera {
        eye: [-8.5, 4.5, 20.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.,
        near: 0.1,
        far: 128.,
    };
    for _ in 0..150 {
        let mut ready = false;
        *number += 1;
        let (pixels, _) = gpu
            .readback_with(&canvas, |q, e, t, _| {
                let m = scene
                    .render(
                        q,
                        e,
                        Frame {
                            epoch: &epoch,
                            number: *number,
                            target: t,
                            camera,
                            budget: Default::default(),
                        },
                    )
                    .unwrap();
                ready = m.pending == 0;
                Ok(true)
            })
            .unwrap();
        if ready {
            let offset = 4 * (32 * 65 + 32);
            return pixels[offset..offset + 4].try_into().unwrap();
        }
    }
    panic!("render queue did not settle");
}

#[test]
#[ignore = "requires a wgpu adapter"]
fn gpu_wire_column_to_lit_mesh_and_epoch_reset() {
    let mut gpu = Offscreen::new().unwrap();
    let mut palette = [[0; 4]; 256];
    palette[1] = [255, 0, 0, 255];
    palette[255] = [255, 0, 255, 255];
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 4, palette);
    let mut view = View::new(scene.epoch());
    let mut number = 0;
    let empty = center(&mut gpu, &mut scene, &mut number);
    let map = |state| (state == 0x1234).then_some(1);
    let apply = |v: &mut View, n, packet: Vec<u8>| v.apply(n, &decode(&packet, true).unwrap());
    assert_eq!(
        apply(&mut view, 1, fixture(-1, 0, false, 1, 0x1234, 0)),
        Err(Error::MissingColumn)
    );
    assert_eq!(
        apply(&mut view, 1, fixture(i32::MIN, 0, true, 1, 0, 0)),
        Err(Error::Coordinates)
    );
    apply(&mut view, 1, fixture(-1, 0, true, 1, 0x1234, 0)).unwrap();
    assert_eq!(view.biome(-9, 15), Some(247));
    assert_eq!(view.state([-9, 4, 15]), Some(0x1234));
    assert_eq!(view.state([-9, 15, 4]), Some(0));
    assert_eq!(view.publish(&mut scene, 0, map).unwrap().pending, 1);
    view.publish(&mut scene, 1, map).unwrap();
    let dark = center(&mut gpu, &mut scene, &mut number);
    assert_ne!(dark, empty);
    assert_eq!(&dark[1..], &[0, 0, 255]);
    // Only the neighboring section changes. The existing marker face must relight.
    apply(&mut view, 2, fixture(-1, 1, true, 1, 0, 15)).unwrap();
    assert_eq!(view.publish(&mut scene, 1, map).unwrap().pending, 1);
    view.publish(&mut scene, 1, map).unwrap();
    let lit = center(&mut gpu, &mut scene, &mut number);
    assert!(lit[0] > dark[0], "{lit:?} vs {dark:?}");
    apply(&mut view, 3, fixture(-1, 1, true, 0, 0, 0)).unwrap();
    view.publish(&mut scene, 2, map).unwrap();
    assert_eq!(center(&mut gpu, &mut scene, &mut number), dark);
    assert_eq!(
        apply(&mut view, 3, fixture(-1, 0, true, 0, 0, 0)),
        Err(Error::Order)
    );
    // Same low byte, different full state. Require the diagnostic material.
    apply(&mut view, 4, fixture(-1, 0, false, 1, 0x3434, 0)).unwrap();
    assert_eq!(view.publish(&mut scene, 1, map).unwrap().unmapped_cells, 1);
    let missing = center(&mut gpu, &mut scene, &mut number);
    assert!(missing[2] > 0 && missing[2] == missing[0]);
    apply(&mut view, 5, fixture(-1, 0, true, 2, 0x1234, 0)).unwrap();
    assert_eq!(view.state([-9, 4, 15]), None);
    assert_eq!(view.state([-9, 20, 15]), Some(0x1234));
    view.publish(&mut scene, 2, map).unwrap();
    assert_eq!(center(&mut gpu, &mut scene, &mut number), empty);
    apply(&mut view, 6, fixture(-1, 0, true, 0, 0, 0)).unwrap();
    assert_eq!(view.biome(-9, 15), None);
    view.publish(&mut scene, 1, map).unwrap();
    scene.reset();
    assert_eq!(
        view.publish(&mut scene, 1, map),
        Err(Error::Presentation(session::Error::WrongSession))
    );
}
