//! Compressed in-memory offers must not outlive the session that received them.
use super::*;

fn offer(hash: &[u8]) -> Vec<u8> {
    let mut body = vec![0x48];
    body.extend(frame(b"https://packs.invalid/test.zip"));
    body.extend(frame(hash));
    body
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pack_offer_before_join_closes_session_without_reply() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    let bytes = zipped(&offer(&[b'a'; 40]));
    assert_eq!(
        play.receive(&mut h.scene, &mut bytes.as_slice()),
        Err(Error::Phase)
    );
    assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
    assert_eq!(
        play.receive(&mut h.scene, &mut zipped(JOIN).as_slice()),
        Err(Error::Closed)
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_malformed_pack_offer_retires_queued_replies_before_reconnect() {
    let mut h = Harness::new(true);
    let framing = Framing::negotiated(&[0]).unwrap();
    let valid = offer(&[b'a'; 40]);
    let truncated = &valid[..valid.len() - 1];
    let mut trailing = valid.clone();
    trailing.push(0);
    let mut invalid_url = valid.clone();
    invalid_url[2] = 0xff;
    for malformed in [truncated, &trailing, &invalid_url] {
        let mut play = Session::new(&mut h.scene, framing);
        let epoch = h.scene.epoch();
        assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
        assert_eq!(one(&mut play, &mut h, &[0, 7]), Event::KeepAlive(7));
        assert_eq!(one(&mut play, &mut h, &valid), Event::PackDeclined);

        // Both frames are complete. The malformed fields cannot consume
        // bytes from the following packet or release either pending reply.
        let suffix = zipped(&[0, 8]);
        let bytes = [zipped(malformed), suffix.clone()].concat();
        let mut input = bytes.as_slice();
        assert!(matches!(
            play.receive(&mut h.scene, &mut input),
            Err(Error::Wire(_))
        ));
        assert!(!h.scene.is_current(&epoch));
        assert_eq!(play.dimension(), None);
        assert_eq!(play.take_reply(&h.scene), Err(Error::Closed));
        assert_eq!(play.receive(&mut h.scene, &mut input), Err(Error::Closed));
        assert_eq!(input, suffix);
    }

    let mut fresh = Session::new(&mut h.scene, framing);
    assert!(matches!(one(&mut fresh, &mut h, JOIN), Event::Join(_)));
    assert_eq!(fresh.take_reply(&h.scene), Ok(None));
    let hash = [b'b'; 40];
    assert_eq!(one(&mut fresh, &mut h, &offer(&hash)), Event::PackDeclined);
    let mut decline = vec![0x19, 40];
    decline.extend(hash);
    decline.push(1);
    assert_eq!(fresh.take_reply(&h.scene), Ok(Some(zipped(&decline))));
    assert_eq!(fresh.take_reply(&h.scene), Ok(None));
}
