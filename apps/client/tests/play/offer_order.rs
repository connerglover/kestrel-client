//! Queue both declines before draining replies from an authored play stream.
use super::*;

fn offer(hash: &[u8; 40]) -> Vec<u8> {
    let url = b"https://packs.invalid/test.zip";
    let mut body = vec![0x48];
    body.extend(frame(url));
    body.extend(frame(hash));
    zipped(&body)
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pack_declines_keep_order_and_framing_across_threshold_change() {
    let mut h = Harness::new(true);
    let before = Framing::negotiated(&[44]).unwrap();
    let after = Framing::negotiated(&[43]).unwrap();
    let mut session = Session::new(&mut h.scene, before);
    let first = b"0123456789abcdef0123456789abcdef01234567";
    let second = b"fedcba9876543210fedcba9876543210fedcba98";

    // Both offers are compressed. A decline is exactly 43 bytes, so only
    // the second decline reaches the active compression threshold.
    let bytes = [
        frame(&[&[0][..], JOIN].concat()),
        offer(first),
        frame(&[0, 0, 0xac, 2]),
        frame(&[0, 0x46, 43]),
        offer(second),
        frame(&[0, 0, 7]),
    ]
    .concat();
    let mut input = bytes.as_slice();
    let mut receive = || session.receive(&mut h.scene, &mut input).unwrap();
    assert!(matches!(receive(), Event::Join(_)));
    assert_eq!(receive(), Event::PackDeclined);
    assert_eq!(receive(), Event::KeepAlive(300));
    assert_eq!(receive(), Event::Compression);
    assert_eq!(receive(), Event::PackDeclined);
    assert_eq!(receive(), Event::KeepAlive(7));
    assert!(input.is_empty());

    let mut check = |framing: Framing, id: u8, payload: &[u8]| {
        let reply = session.take_reply(&h.scene).unwrap().unwrap();
        let mut wire = reply.as_slice();
        let packet = framing.read(&mut wire).unwrap();
        assert_eq!(packet.id(), id);
        assert_eq!(packet.payload(), payload);
        assert!(wire.is_empty());
    };
    check(before, 0x19, &[&[40][..], first, &[1]].concat());
    check(before, 0, &[0xac, 2]);
    check(after, 0x19, &[&[40][..], second, &[1]].concat());
    check(after, 0, &[7]);
    assert_eq!(session.take_reply(&h.scene).unwrap(), None);
}
