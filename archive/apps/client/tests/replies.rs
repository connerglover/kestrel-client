//! Authored protocol-47 fixtures for play replies.

use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use kestrel_client::play::{Event, Session};
use kestrel_protocol::framing::Framing;
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::io::{Read, Write};

fn frame(body: &[u8]) -> Vec<u8> {
    assert!(body.len() < 128);
    [&[body.len() as u8][..], body].concat()
}

fn pose(body_id: u8, feet: [f64; 3], yaw: f32, pitch: f32, tail: u8) -> Vec<u8> {
    let mut body = vec![body_id];
    for coordinate in feet {
        body.extend(coordinate.to_be_bytes());
    }
    body.extend(yaw.to_be_bytes());
    body.extend(pitch.to_be_bytes());
    body.push(tail);
    body
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_session_replies_across_fragments_and_compression() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let mut session = Session::new(&mut scene, Framing::default());

    let join = frame(b"\x01\0\0\0\x42\0\0\x01\x02\x04flat\0");
    let mut input = join.as_slice();
    assert!(matches!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::Join(_))
    ));
    assert!(input.is_empty());
    assert_eq!(session.take_reply(&scene).unwrap(), None);

    let correction = frame(&pose(0x08, [10., 64., -20.], 90., -10., 0));
    let mut prefix = &correction[..12];
    assert_eq!(session.ingest(&mut scene, &mut prefix).unwrap(), None);
    assert!(prefix.is_empty());
    assert_eq!(session.take_reply(&scene).unwrap(), None);
    let mut suffix = &correction[12..];
    assert_eq!(
        session.ingest(&mut scene, &mut suffix).unwrap(),
        Some(Event::Correction)
    );
    assert!(suffix.is_empty());
    assert_eq!(
        session.take_reply(&scene).unwrap(),
        Some(frame(&pose(0x06, [10., 64., -20.], 90., -10., 0)))
    );
    assert_eq!(session.take_reply(&scene).unwrap(), None);

    // One read contains a vanilla-format keepalive, Set Compression, and the
    // first frame under the new threshold. Each ingest stops at its boundary.
    let relative = pose(0x08, [0.25, 65., -0.5], 180., 2., 0x15);
    let wrapped = frame(&[&[0][..], &relative].concat());
    let bytes = [b"\x03\0\xac\x02\x02\x46\x40".as_slice(), &wrapped].concat();
    let mut input = bytes.as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::KeepAlive(300))
    );
    assert_eq!(input, &bytes[4..]);
    assert_eq!(
        session.take_reply(&scene).unwrap().as_deref(),
        Some(b"\x03\0\xac\x02".as_slice())
    );
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::Compression)
    );
    assert_eq!(input, wrapped);
    assert_eq!(session.take_reply(&scene).unwrap(), None);
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::Correction)
    );
    assert!(input.is_empty());
    let expected = pose(0x06, [10.25, 65., -20.5], 180., -8., 0);
    assert_eq!(
        session.take_reply(&scene).unwrap(),
        Some(frame(&[&[0][..], &expected].concat()))
    );

    // Encode the transition at the old threshold and the next keepalive at
    // the new one using fixture-owned framing.
    let transition = frame(&[0, 0x46, 1]);
    let mut input = transition.as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::Compression)
    );
    assert!(input.is_empty());
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::fast());
    zlib.write_all(&[0, 0xff, 0xff, 0xff, 0xff, 0x0f]).unwrap();
    let next = frame(&[&[6][..], &zlib.finish().unwrap()].concat());
    let mut input = next.as_slice();
    assert_eq!(
        session.ingest(&mut scene, &mut input).unwrap(),
        Some(Event::KeepAlive(-1))
    );
    assert!(input.is_empty());
    let reply = session.take_reply(&scene).unwrap().unwrap();
    assert_eq!(usize::from(reply[0]), reply.len() - 1);
    assert_eq!(reply[1], 6);
    let mut body = Vec::new();
    ZlibDecoder::new(&reply[2..])
        .read_to_end(&mut body)
        .unwrap();
    assert_eq!(body, [0, 0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(session.take_reply(&scene).unwrap(), None);
}
