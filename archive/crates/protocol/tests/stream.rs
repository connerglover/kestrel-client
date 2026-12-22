use kestrel_protocol::{Error, stream::Assembler};

#[test]
fn splits_three_byte_prefix_and_payload() {
    let mut frame = vec![0x80, 0x80, 0x01];
    frame.resize(3 + (1 << 14), 7);

    for split in [1, 2, 3, 4, frame.len() - 1] {
        let mut assembler = Assembler::default();
        assert!(assembler.is_empty());
        let (mut first, mut second) = frame.split_at(split);
        assert_eq!(assembler.push(&mut first), Ok(None));
        assert!(first.is_empty());
        assert!(!assembler.is_empty());
        assert_eq!(assembler.push(&mut &[][..]), Ok(None));
        assert_eq!(assembler.push(&mut second), Ok(Some(frame.clone())));
        assert!(second.is_empty());
        assert!(assembler.is_empty());
    }
}

#[test]
fn coalesced_frames_leave_the_next_prefix_unread() {
    let first = [2, 0, 7];
    let second = [1, 9];
    let wire = [first.as_slice(), second.as_slice()].concat();
    let mut input = wire.as_slice();
    let mut assembler = Assembler::default();
    assert_eq!(assembler.push(&mut input), Ok(Some(first.to_vec())));
    assert_eq!(input, second);
    assert!(assembler.is_empty());
    assert_eq!(assembler.push(&mut input), Ok(Some(second.to_vec())));
    assert!(input.is_empty());
}

#[test]
fn invalid_prefix_is_terminal_without_reading_ahead() {
    for (mut input, expected) in [
        (&[0, 1, 3][..], Error::FrameSize),
        (&[0x80, 0, 1, 3][..], Error::FrameSize),
        (&[0x80, 0x80, 0x80, 1, 3][..], Error::VarInt),
    ] {
        let mut assembler = Assembler::default();
        assert_eq!(assembler.push(&mut input).as_ref(), Err(&expected));
        assert_eq!(input, [1, 3]);
        assert!(!assembler.is_empty());
        assert_eq!(assembler.push(&mut input).as_ref(), Err(&expected));
        assert_eq!(input, [1, 3]);
    }
}

#[test]
fn eof_between_prefix_bytes_or_before_payload_completion_is_partial() {
    for mut partial in [&[0x80][..], &[0x80, 0x80][..], &[2][..], &[2, 0][..]] {
        let mut assembler = Assembler::default();
        assert_eq!(assembler.push(&mut partial), Ok(None));
        assert!(partial.is_empty());
        assert!(!assembler.is_empty());
    }
}
