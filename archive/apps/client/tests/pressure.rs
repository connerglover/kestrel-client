//! Authored protocol-47 fixtures for session pressure and reply ordering.

use kestrel_client::{
    Error,
    play::{Event, Session},
};
use kestrel_protocol::framing::Framing;
use kestrel_scene::session::{self, Scene};
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::io::Read;

fn joined(scene: &mut Scene) -> Session {
    let mut session = Session::new(scene, Framing::default());
    let mut join = b"\x0f\x01\0\0\0\x42\0\0\x01\x02\x04flat\0".as_slice();
    assert!(matches!(
        session.ingest(scene, &mut join).unwrap(),
        Some(Event::Join(_))
    ));
    assert!(join.is_empty());
    session
}

fn keepalive(session: &mut Session, scene: &mut Scene, id: u8) {
    assert_eq!(
        session.ingest(scene, &mut [2, 0, id].as_slice()).unwrap(),
        Some(Event::KeepAlive(i32::from(id)))
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_reply_capacity_retires_session_and_blocks_old_replies() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    for id in 0..32 {
        keepalive(&mut session, &mut scene, id);
    }
    assert_eq!(session.take_reply(&scene).unwrap(), Some(vec![2, 0, 0]));
    keepalive(&mut session, &mut scene, 32);

    let mut input = [2, 0, 33, 2, 0, 34].as_slice();
    assert_eq!(session.ingest(&mut scene, &mut input), Err(Error::Capacity));
    assert_eq!(input, [2, 0, 34]);
    assert_eq!(session.dimension(), None);
    assert_eq!(session.take_reply(&scene), Err(Error::Closed));
    assert_eq!(session.ingest(&mut scene, &mut input), Err(Error::Closed));
    assert_eq!(input, [2, 0, 34]);

    let mut next = joined(&mut scene);
    assert_eq!(next.take_reply(&scene).unwrap(), None);
    keepalive(&mut next, &mut scene, 42);
    assert_eq!(next.take_reply(&scene).unwrap(), Some(vec![2, 0, 42]));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_split_malformed_prefix_retires_epoch_without_consuming_suffix() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);

    let mut first = [2, 0, 9, 0x80].as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut first).unwrap(),
        Some(Event::KeepAlive(9))
    );
    assert_eq!(first, [0x80]);
    assert_eq!(session.ingest(&mut scene, &mut first).unwrap(), None);
    assert!(first.is_empty());

    let mut next = [0x80, 0x80, 2, 0, 10].as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut next),
        Err(Error::Wire(kestrel_protocol::Error::VarInt))
    );
    assert_eq!(next, [2, 0, 10]);
    assert_eq!(session.take_reply(&scene), Err(Error::Closed));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_queued_replies_keep_their_encoding_and_expire_on_epoch_reset() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = joined(&mut scene);
    keepalive(&mut session, &mut scene, 7);

    let mut input = [2, 0x46, 3, 3, 0, 0, 8, 3, 0, 0x46, 1].as_slice();
    for event in [Event::Compression, Event::KeepAlive(8), Event::Compression] {
        assert_eq!(session.ingest(&mut scene, &mut input).unwrap(), Some(event));
    }
    assert!(input.is_empty());

    // Python zlib.compress(bytes([0, 9])) with the protocol envelope prepended.
    let compressed = [11, 2, 120, 156, 99, 224, 4, 0, 0, 11, 0, 10];
    let mut input = compressed.as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::KeepAlive(9))
    );
    assert!(input.is_empty());

    assert_eq!(session.take_reply(&scene).unwrap(), Some(vec![2, 0, 7]));
    assert_eq!(session.take_reply(&scene).unwrap(), Some(vec![3, 0, 0, 8]));
    let reply = session.take_reply(&scene).unwrap().unwrap();
    assert_eq!(usize::from(reply[0]), reply.len() - 1);
    assert_eq!(reply[1], 2);
    let mut body = Vec::new();
    flate2::read::ZlibDecoder::new(&reply[2..])
        .read_to_end(&mut body)
        .unwrap();
    assert_eq!(body, [0, 9]);

    let mut input = compressed.as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::KeepAlive(9))
    );
    scene.reset();
    assert_eq!(
        session.take_reply(&scene),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    let mut next = joined(&mut scene);
    assert_eq!(next.take_reply(&scene).unwrap(), None);
}
