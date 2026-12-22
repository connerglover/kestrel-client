// SPDX-License-Identifier: GPL-3.0-only
//! Child endpoint for the two embedded display guests. One pipe, one activation.
//! The supervisor owns channel isolation, rolling budgets and the watchdog.

use crate::probe::{FPS, KEYS};
use crate::wire::{Op, Packet, SIZE};
use kestrel_runtime::{Guest, Kind};
use std::io::{BufRead, BufReader, Read, Write};

const FAILED: &str = "display worker failed";

fn send(output: &mut impl Write, packet: Packet) -> Result<(), &'static str> {
    let bytes = packet.encode();
    // Check the reply against the same value and fuel bounds used by the supervisor.
    Packet::decode(bytes).ok_or(FAILED)?;
    output
        .write_all(&bytes)
        .and_then(|()| output.flush())
        .map_err(|_| FAILED)
}

pub fn serve(input: impl Read, mut output: impl Write) -> Result<(), &'static str> {
    let mut input = BufReader::with_capacity(SIZE, input);
    let mut bytes = [0; SIZE];
    input.read_exact(&mut bytes).map_err(|_| FAILED)?;
    let hello = Packet::decode(bytes).ok_or(FAILED)?;
    if hello.op != Op::Hello {
        return Err(FAILED);
    }
    let module = match hello.kind {
        Kind::Fps => FPS,
        Kind::Actions => KEYS,
    };
    let mut guest = Guest::new(hello.kind, module).map_err(|_| FAILED)?;
    send(
        &mut output,
        Packet {
            op: Op::Ready,
            ..hello
        },
    )?;

    // EOF is normal only after a complete handshake or reply. Once any byte
    // arrives, require a whole packet before entering the interpreter.
    let mut last_seq = 0_u64;
    while !input.fill_buf().map_err(|_| FAILED)?.is_empty() {
        input.read_exact(&mut bytes).map_err(|_| FAILED)?;
        let call = Packet::decode(bytes).ok_or(FAILED)?;
        if call.op != Op::Call
            || call.kind != hello.kind
            || call.generation != hello.generation
            || Some(call.seq) != last_seq.checked_add(1)
        {
            return Err(FAILED);
        }
        let (value, consumed) = guest.call_metered(call.value).map_err(|_| FAILED)?;
        if value != call.value || consumed == 0 {
            return Err(FAILED);
        }
        let fuel = u32::try_from(consumed).map_err(|_| FAILED)?;
        send(
            &mut output,
            Packet {
                op: Op::Reply,
                fuel,
                ..call
            },
        )?;
        last_seq = call.seq;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: Packet = Packet {
        op: Op::Hello,
        kind: Kind::Fps,
        generation: 37,
        seq: 0,
        value: 0,
        fuel: 0,
    };
    const CALL: Packet = Packet {
        op: Op::Call,
        seq: 1,
        value: 36,
        ..HELLO
    };

    #[test]
    fn serves_both_embedded_guests_in_order_with_actual_fuel() {
        for (kind, limit) in [(Kind::Fps, u16::MAX), (Kind::Actions, 127)] {
            let hello = Packet { kind, ..HELLO };
            let first = Packet {
                kind,
                value: limit,
                ..CALL
            };
            let second = Packet {
                seq: 2,
                value: 0,
                ..first
            };
            let input = [hello.encode(), first.encode(), second.encode()].concat();
            let mut out = Vec::new();
            serve(input.as_slice(), &mut out).unwrap();
            assert_eq!(out.len(), 3 * SIZE);
            assert_eq!(
                out[..SIZE],
                Packet {
                    op: Op::Ready,
                    ..hello
                }
                .encode()
            );
            let module = if kind == Kind::Fps { FPS } else { KEYS };
            let mut guest = Guest::new(kind, module).unwrap();
            for (&raw, request) in out[SIZE..]
                .as_chunks::<SIZE>()
                .0
                .iter()
                .zip([first, second])
            {
                let (_, consumed) = guest.call_metered(request.value).unwrap();
                assert!(consumed > 0);
                let fuel = u32::try_from(consumed).unwrap();
                assert_eq!(
                    raw,
                    Packet {
                        op: Op::Reply,
                        fuel,
                        ..request
                    }
                    .encode()
                );
            }
        }
    }

    #[test]
    fn eof_only_between_complete_messages_after_hello() {
        let data = [HELLO.encode(), CALL.encode()].concat();
        for end in 0..=data.len() {
            let mut out = Vec::new();
            let result = serve(&data[..end], &mut out);
            assert_eq!(result.is_ok(), end == SIZE || end == data.len());
            assert_eq!(out.len(), end / SIZE * SIZE);
        }
    }

    #[test]
    fn rejects_wrong_direction_replays_gaps_and_activation_changes() {
        let mut out = Vec::new();
        assert_eq!(serve(CALL.encode().as_slice(), &mut out), Err(FAILED));
        assert!(out.is_empty());
        let next = Packet { seq: 2, ..CALL };
        for invalid in [
            HELLO,
            Packet {
                op: Op::Ready,
                ..HELLO
            },
            CALL,
            Packet { seq: 3, ..next },
            Packet {
                kind: Kind::Actions,
                ..next
            },
            Packet {
                generation: 38,
                ..next
            },
            Packet {
                op: Op::Reply,
                fuel: 1,
                ..next
            },
        ] {
            let data = [
                HELLO.encode(),
                CALL.encode(),
                invalid.encode(),
                next.encode(),
            ]
            .concat();
            out.clear();
            assert_eq!(serve(data.as_slice(), &mut out), Err(FAILED));
            assert_eq!(out.len(), 2 * SIZE);
        }
    }

    #[test]
    fn transport_errors_are_terminal_and_redacted() {
        let mut too_short = [0_u8; SIZE - 1];
        assert_eq!(
            serve(HELLO.encode().as_slice(), &mut too_short[..]),
            Err(FAILED)
        );

        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("private diagnostic"))
            }
        }
        let data = HELLO.encode();
        let mut out = Vec::new();
        assert_eq!(serve(data.as_slice().chain(Broken), &mut out), Err(FAILED));
        assert_eq!(out.len(), SIZE);
    }
}
