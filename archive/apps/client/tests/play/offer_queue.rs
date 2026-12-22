//! Authored pack offers exercise the session reply queue without fetching a pack.
use super::*;

fn joined(scene: &mut Scene) -> Session {
    let mut play = Session::new(scene, Framing::default());
    assert!(matches!(
        play.receive(scene, &mut frame(JOIN).as_slice()),
        Ok(Event::Join(_))
    ));
    play
}

fn offer(id: u8) -> Vec<u8> {
    let mut body = vec![0x48];
    body.extend(frame(b"https://packs.invalid/test.zip"));
    body.extend(frame(format!("{id:040x}").as_bytes()));
    frame(&body)
}

fn decline(id: u8) -> Vec<u8> {
    let mut reply = vec![43, 0x19, 40]; // Frame length, status packet, hash length.
    reply.extend(format!("{id:040x}").bytes());
    reply.push(1); // Declined
    reply
}

fn enqueue(play: &mut Session, scene: &mut Scene, id: u8) {
    let bytes = offer(id);
    let mut input = bytes.as_slice();
    assert_eq!(play.receive(scene, &mut input), Ok(Event::PackDeclined));
    assert!(input.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pack_declines_preserve_hash_order_and_reuse_freed_capacity() {
    let mut h = Harness::new(true);
    let scene = &mut h.scene;
    let mut play = joined(scene);
    for id in 0..32 {
        enqueue(&mut play, scene, id);
    }
    assert_eq!(play.take_reply(scene), Ok(Some(decline(0))));
    enqueue(&mut play, scene, 32);
    for id in 1..=32 {
        assert_eq!(play.take_reply(scene), Ok(Some(decline(id))));
    }
    assert_eq!(play.take_reply(scene), Ok(None));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pack_declines_expire_on_overflow_and_scene_reset() {
    let mut h = Harness::new(true);
    let scene = &mut h.scene;
    let mut play = joined(scene);
    for id in 0..32 {
        enqueue(&mut play, scene, id);
    }
    let suffix = offer(33);
    let bytes = [offer(32), suffix.clone()].concat();
    let mut input = bytes.as_slice();
    assert_eq!(play.receive(scene, &mut input), Err(Error::Capacity));
    assert_eq!(play.dimension(), None);
    assert_eq!(play.take_reply(scene), Err(Error::Closed));
    assert_eq!(play.receive(scene, &mut input), Err(Error::Closed));
    assert_eq!(input, suffix);

    let mut replacement = joined(scene);
    assert_eq!(replacement.take_reply(scene), Ok(None));
    enqueue(&mut replacement, scene, 34);
    scene.reset();
    assert_eq!(
        replacement.take_reply(scene),
        Err(Error::Presentation(session::Error::WrongSession))
    );
    let mut fresh = joined(scene);
    assert_eq!(fresh.take_reply(scene), Ok(None));
    enqueue(&mut fresh, scene, 35);
    assert_eq!(fresh.take_reply(scene), Ok(Some(decline(35))));
    assert_eq!(fresh.take_reply(scene), Ok(None));
}
