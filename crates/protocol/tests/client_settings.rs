use flate2::read::ZlibDecoder;
use kestrel_protocol::{framing::Framing, outbound::Outbound};
use std::io::Read;

const BODY: &[u8; 11] = b"\x15\x05en_US\x06\x02\x00\x00";
const OFF: &[u8] = &[255, 255, 255, 255, 15]; // VarInt -1

#[test]
fn settings_threshold_counts_the_packet_id_but_neither_length_prefix() {
    let settings = Outbound::ClientSettings;
    assert_eq!(settings.body().unwrap().as_slice(), BODY);
    for mode in [Framing::default(), Framing::negotiated(OFF).unwrap()] {
        let wire = mode.encode(&settings).unwrap();
        assert_eq!(wire[0], 11);
        assert_eq!(&wire[1..], BODY);
    }

    let below = Framing::negotiated(&[12]).unwrap();
    let wire = below.encode(&settings).unwrap();
    assert_eq!(wire[..2], [12, 0]);
    assert_eq!(&wire[2..], BODY);

    for threshold in [0, 10, 11] {
        let mode = Framing::negotiated(&[threshold]).unwrap();
        let wire = mode.encode(&settings).unwrap();
        assert_eq!(usize::from(wire[0]), wire.len() - 1);
        assert_eq!(wire[1], 11);
        let mut decoder = ZlibDecoder::new(&wire[2..]);
        let mut body = Vec::new();
        decoder.read_to_end(&mut body).unwrap();
        assert_eq!(decoder.total_in(), (wire.len() - 2) as u64);
        assert_eq!(body.as_slice(), BODY);
    }
}

#[test]
fn settings_frames_remain_separate_across_compression_changes() {
    // Each incoming Set Compression uses the preceding mode. The next
    // outgoing settings frame uses the newly negotiated threshold.
    let changes = [&[2, 0x46, 11, 3, 0, 0x46, 12, 7, 0, 0x46][..], OFF].concat();
    let mut incoming = changes.as_slice();
    let mut mode = Framing::default();
    let mut outgoing = mode.encode(&Outbound::ClientSettings).unwrap();
    let mut boundaries = vec![(mode, outgoing.len())];
    for remaining in [12, 8, 0] {
        let change = mode.read(&mut incoming).unwrap();
        assert_eq!(change.id(), 0x46);
        assert_eq!(incoming.len(), remaining);
        mode = Framing::negotiated(change.payload()).unwrap();
        outgoing.extend(mode.encode(&Outbound::ClientSettings).unwrap());
        boundaries.push((mode, outgoing.len()));
    }
    assert_eq!(mode, Framing::default());

    let mut stream = outgoing.as_slice();
    for (framing, end) in boundaries {
        let packet = framing.read(&mut stream).unwrap();
        assert_eq!(packet.id(), BODY[0]);
        assert_eq!(packet.payload(), &BODY[1..]);
        assert_eq!(stream, &outgoing[end..]);
    }
    assert!(stream.is_empty());
}
