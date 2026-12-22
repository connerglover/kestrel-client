//! Authored protocol 47 cells. Measure submitted faces on each side of x=0.
use kestrel_client::{
    play::{Event, Session},
    terrain::Terrain,
};
use kestrel_protocol::framing::Framing;
use kestrel_scene::{
    gpu::{Camera, Stats},
    session::{Frame, Scene},
};
use kestrel_studio::{
    capture::{self, Offscreen},
    paint::Canvas,
};

const GLASS: u16 = 20 << 4;
const RED_GLASS: u16 = (95 << 4) | 14;
const STONE: u16 = 1 << 4;

fn varint(mut value: usize, bytes: &mut Vec<u8>) {
    while value >= 128 {
        bytes.push(value as u8 | 128);
        value >>= 7;
    }
    bytes.push(value as u8);
}

fn receive(session: &mut Session, scene: &mut Scene, body: &[u8]) -> Event {
    let mut bytes = Vec::new();
    varint(body.len(), &mut bytes);
    bytes.extend(body);
    let mut input = bytes.as_slice();
    let event = session.receive(scene, &mut input).unwrap();
    assert!(input.is_empty());
    event
}

fn columns() -> Vec<u8> {
    // Bulk column headers and one sky-lit section per column.
    let mut body = vec![0x26, 1, 2];
    for x in [-1i32, 0] {
        body.extend(x.to_be_bytes());
        body.extend(0i32.to_be_bytes());
        body.extend(1u16.to_be_bytes());
    }
    for x in [15, 0] {
        let mut data = vec![0; 12288 + 256];
        let offset = 2 * (x + 8 * 16 + 4 * 256);
        data[offset..offset + 2].copy_from_slice(&GLASS.to_le_bytes());
        data[10240..12288].fill(255);
        body.extend(data);
    }
    body
}

// Filter at draw time, after meshing with the actual neighbor. This distinguishes
// a missing opaque backing from an extra face on the glass side of the seam.
fn draw_region(gpu: &mut Offscreen, scene: &mut Scene, number: &mut u64, x: i32) -> Stats {
    let mut canvas = Canvas::new();
    canvas.reset(32, 32);
    let epoch = scene.epoch();
    let camera = Camera {
        eye: [0., 4.5, 14.],
        yaw: 0.,
        pitch: 0.,
        fov_y: 1.,
        near: 0.1,
        far: 64.,
    };
    for _ in 0..150 {
        *number += 1;
        let mut ready = None;
        gpu.readback_with(&canvas, |queue, encoder, target, _| {
            let metrics = scene
                .render_filtered(
                    queue,
                    encoder,
                    Frame {
                        epoch: &epoch,
                        number: *number,
                        target,
                        camera,
                        budget: Default::default(),
                    },
                    |region| region == [x, 0, 0],
                )
                .unwrap();
            if metrics.pending == 0 {
                ready = Some(metrics.geometry);
            }
            Ok(true)
        })
        .unwrap();
        if let Some(stats) = ready {
            return stats;
        }
    }
    panic!("seam meshes did not settle");
}

#[test]
#[ignore = "requires a wgpu adapter"]
fn gpu_glass_seams_rebuild_the_unchanged_neighbor_and_keep_opaque_backing() {
    let mut gpu = Offscreen::new().unwrap();
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 4, *terrain.palette());
    let mut session = Session::new(&mut scene, Framing::default());
    let join = b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0";
    assert!(matches!(
        receive(&mut session, &mut scene, join),
        Event::Join(_)
    ));
    assert_eq!(
        receive(&mut session, &mut scene, &columns()),
        Event::Terrain
    );
    let mut number = 0;
    // Only the right cell changes. Equal blended cells hide both inner
    // faces, different blends keep both, and stone keeps only its own.
    for (round, (state, left_faces, right_faces)) in [
        (GLASS, 5, 5),
        (0, 6, 0),
        (GLASS, 5, 5),
        (RED_GLASS, 6, 6),
        (STONE, 5, 6),
        (GLASS, 5, 5),
    ]
    .into_iter()
    .enumerate()
    {
        if round > 0 {
            let mut change = vec![0x22];
            change.extend([0; 8]);
            change.extend([1, 0x08, 4]);
            varint(usize::from(state), &mut change);
            assert_eq!(receive(&mut session, &mut scene, &change), Event::Terrain);
        }
        assert_eq!(session.view().state([-1, 4, 8]), Some(GLASS));
        assert_eq!(session.view().state([0, 4, 8]), Some(state));
        let progress = session
            .present(&mut scene, gpu.queue(), 2, &terrain)
            .unwrap();
        assert_eq!(progress.sent, if round == 0 { 2 } else { 1 });
        assert_eq!((progress.unmapped_cells, progress.pending), (0, 0));
        for (x, faces, blended) in [
            (-1, left_faces, true),
            (0, right_faces, state != 0 && state != STONE),
        ] {
            let stats = draw_region(&mut gpu, &mut scene, &mut number, x);
            assert_eq!(stats.triangles, 2 * faces, "round {round}, section {x}");
            assert_eq!(stats.draws, usize::from(faces != 0));
            assert_eq!(stats.blended_draws, usize::from(blended));
        }
    }
}
