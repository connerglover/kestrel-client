//! Authored clientbound packets. Only scene acceptance is under test.
use kestrel_client::{
    Error,
    play::{Observation, Session},
    terrain::Terrain,
};
use kestrel_protocol::framing::Framing;
use kestrel_scene::session::{self, Scene};
use kestrel_studio::capture::{self, Offscreen};

const MARKER: [i32; 3] = [-1, 0, 0];

fn receive(play: &mut Session, scene: &mut Scene, body: &[u8]) {
    let mut n = body.len();
    let mut frame = Vec::new();
    while n >= 128 {
        frame.push(n as u8 | 128);
        n >>= 7;
    }
    frame.push(n as u8);
    frame.extend(body);
    play.receive(scene, &mut frame.as_slice()).unwrap();
}

fn setup(scene: &mut Scene) -> Session {
    let mut play = Session::new(scene, Framing::default());
    receive(&mut play, scene, b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0");
    let mut columns = vec![0x26, 1, 2];
    for x in [-1i32, 2] {
        columns.extend(x.to_be_bytes());
        columns.extend(0i32.to_be_bytes());
        columns.extend(1u16.to_be_bytes());
    }
    for state in [16, 32] {
        let mut data = vec![0; 12288 + 256];
        data[2 * 15] = state;
        data[0] = 31; // Mapped ID, unsupported variant.
        columns.extend(data);
    }
    receive(&mut play, scene, &columns);
    for (id, kind) in [(1, 90), (2, 93)] {
        let mut body = vec![0x0f, id, kind];
        body.extend([0; 21]);
        body.push(127);
        receive(&mut play, scene, &body);
    }
    play
}

fn change(y: u8, state: u8) -> Vec<u8> {
    let mut body = vec![0x22];
    body.extend((-1i32).to_be_bytes());
    body.extend(0i32.to_be_bytes());
    body.extend([1, 0xf0, y, state]);
    body
}

#[test]
#[ignore = "requires a wgpu adapter"]
fn gpu_revisions_follow_accepted_sections_and_moving_batches() {
    let gpu = Offscreen::new().unwrap();
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 16, *terrain.palette());
    let mut play = setup(&mut scene);
    let present = |play: &mut Session, scene: &mut Scene| {
        play.present(scene, gpu.queue(), 1, &terrain)
            .unwrap()
            .pending
    };
    let marker = |play: &Session, scene: &Scene| play.observation(scene, MARKER, 1);
    assert_eq!(present(&mut play, &mut scene), 1);
    assert_eq!(marker(&play, &scene), Err(Error::Phase));
    assert_eq!(present(&mut play, &mut scene), 0);
    let first = Observation {
        section_revision: 1,
        entity_revision: 4,
        state: 16,
    };
    assert_eq!(marker(&play, &scene), Ok(first));
    assert_eq!(
        play.observation(&scene, [47, 0, 0], 1)
            .unwrap()
            .section_revision,
        2
    );
    for (pos, id) in [([-16, 0, 0], 1), ([-2, 0, 0], 1), (MARKER, 2), (MARKER, 3)] {
        assert_eq!(play.observation(&scene, pos, id), Err(Error::Phase));
    }

    // A single edit in an omitted section cannot establish full receipt.
    receive(&mut play, &mut scene, &change(16, 16));
    assert_eq!(marker(&play, &scene), Err(Error::Phase));
    assert_eq!(present(&mut play, &mut scene), 0);
    assert_eq!(play.observation(&scene, [-1, 16, 0], 1), Err(Error::Phase));
    assert_eq!(marker(&play, &scene), Ok(first));
    receive(&mut play, &mut scene, &change(0, 17));
    assert_eq!(present(&mut play, &mut scene), 0);
    let edited = Observation {
        section_revision: 4,
        state: 17,
        ..first
    };
    assert_eq!(marker(&play, &scene), Ok(edited));

    receive(&mut play, &mut scene, &[0x1c, 1, 0, 32, 127]);
    assert_eq!(present(&mut play, &mut scene), 0);
    assert_eq!(marker(&play, &scene), Err(Error::Phase));
    receive(&mut play, &mut scene, &[0x1c, 1, 0, 0, 127]);
    assert_eq!(marker(&play, &scene), Err(Error::Phase));
    assert_eq!(present(&mut play, &mut scene), 0);
    assert_eq!(
        marker(&play, &scene),
        Ok(Observation {
            entity_revision: 8,
            ..edited
        })
    );
    let mut unload = vec![0x21];
    unload.extend((-1i32).to_be_bytes());
    unload.extend([0, 0, 0, 0, 1, 0, 0, 0]);
    receive(&mut play, &mut scene, &unload);
    assert_eq!(present(&mut play, &mut scene), 1);
    assert_eq!(present(&mut play, &mut scene), 0);
    assert_eq!(marker(&play, &scene), Err(Error::Phase));
    assert!(play.observation(&scene, [47, 0, 0], 1).is_ok());
    receive(&mut play, &mut scene, &[0x13, 1, 1]);
    assert_eq!(present(&mut play, &mut scene), 0);
    assert_eq!(play.observation(&scene, [47, 0, 0], 1), Err(Error::Phase));
    scene.reset();
    assert_eq!(
        marker(&play, &scene),
        Err(Error::Presentation(session::Error::WrongSession))
    );
}

#[test]
#[ignore = "requires a wgpu adapter"]
fn gpu_custom_mapping_and_failed_batch_cannot_supply_evidence() {
    let gpu = Offscreen::new().unwrap();
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 16, *terrain.palette());
    let mut play = setup(&mut scene);
    play.publish(&mut scene, 2, |s| terrain.slot(s), terrain.palette())
        .unwrap();
    assert_eq!(play.observation(&scene, MARKER, 1), Err(Error::Phase));
    // Simulate another writer advancing each sequence before submission.
    let mut play = setup(&mut scene);
    scene.update(&scene.epoch(), 1, [0; 3], None).unwrap();
    assert_eq!(
        play.present(&mut scene, gpu.queue(), 2, &terrain),
        Err(Error::Presentation(session::Error::OutOfOrder))
    );
    assert_eq!(play.observation(&scene, MARKER, 1), Err(Error::Phase));
    let mut play = setup(&mut scene);
    scene.moving_instances(&scene.epoch(), 4, &[], &[]).unwrap();
    assert_eq!(
        play.present(&mut scene, gpu.queue(), 2, &terrain),
        Err(Error::Presentation(session::Error::OutOfOrder))
    );
    assert_eq!(play.observation(&scene, MARKER, 1), Err(Error::Phase));
    play.close(&mut scene).unwrap();
    assert_eq!(play.observation(&scene, MARKER, 1), Err(Error::Closed));
}
