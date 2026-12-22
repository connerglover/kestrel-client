// SPDX-License-Identifier: GPL-3.0-only
//! Fixed-size display worker frames. The receiver must also match the decoded
//! fields against its channel, handshake state and outstanding request.

use kestrel_runtime::Kind;

pub const SIZE: usize = 32;
const MAGIC: &[u8; 4] = b"KSW1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Op {
    Hello = 1,
    Ready = 2,
    Call = 3,
    Reply = 4,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Packet {
    pub op: Op,
    pub kind: Kind,
    pub generation: u64,
    pub seq: u64,
    pub value: u16,
    pub fuel: u32,
}

impl Packet {
    pub fn encode(self) -> [u8; SIZE] {
        let mut bytes = [0; SIZE];
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4] = self.op as u8;
        bytes[5] = match self.kind {
            Kind::Fps => 1,
            Kind::Actions => 2,
        };
        bytes[6..8].copy_from_slice(&self.value.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.generation.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.seq.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.fuel.to_le_bytes());
        bytes
    }

    pub fn decode(bytes: [u8; SIZE]) -> Option<Self> {
        if &bytes[..4] != MAGIC || bytes[28..] != [0; 4] {
            return None;
        }
        let op = match bytes[4] {
            1 => Op::Hello,
            2 => Op::Ready,
            3 => Op::Call,
            4 => Op::Reply,
            _ => return None,
        };
        let kind = match bytes[5] {
            1 => Kind::Fps,
            2 => Kind::Actions,
            _ => return None,
        };
        let value = u16::from_le_bytes(bytes[6..8].try_into().ok()?);
        let generation = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
        let seq = u64::from_le_bytes(bytes[16..24].try_into().ok()?);
        let fuel = u32::from_le_bytes(bytes[24..28].try_into().ok()?);
        if fuel > 50_000 || (op != Op::Reply && fuel != 0) {
            return None;
        }
        if generation == 0 || (kind == Kind::Actions && value > 127) {
            return None;
        }
        match op {
            Op::Hello | Op::Ready if seq != 0 || value != 0 => None,
            Op::Call | Op::Reply if seq == 0 => None,
            _ => Some(Self {
                op,
                kind,
                generation,
                seq,
                value,
                fuel,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALL: Packet = Packet {
        op: Op::Call,
        kind: Kind::Fps,
        generation: 0x0807_0605_0403_0201,
        seq: 0x100f_0e0d_0c0b_0a09,
        value: 0xabcd,
        fuel: 0,
    };

    #[test]
    fn pins_little_endian_layout() {
        let wire = [
            b'K', b'S', b'W', b'1', 3, 1, 0xcd, 0xab, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
            14, 15, 16, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(CALL.encode(), wire);
        assert_eq!(Packet::decode(wire), Some(CALL));
    }

    #[test]
    fn round_trips_both_kinds_and_nonzero_generation_boundaries() {
        for (kind, max) in [(Kind::Fps, u16::MAX), (Kind::Actions, 127)] {
            for generation in [1, u64::MAX] {
                for (op, seq, value) in [
                    (Op::Hello, 0, 0),
                    (Op::Ready, 0, 0),
                    (Op::Call, 1, 0),
                    (Op::Reply, u64::MAX, max),
                ] {
                    let packet = Packet {
                        op,
                        kind,
                        generation,
                        seq,
                        value,
                        fuel: 0,
                    };
                    assert_eq!(Packet::decode(packet.encode()), Some(packet));
                    assert_eq!(
                        Packet::decode(
                            Packet {
                                generation: 0,
                                ..packet
                            }
                            .encode()
                        ),
                        None
                    );
                }
            }
        }
    }

    #[test]
    fn rejects_unknown_tags_bad_magic_and_nonzero_reserved_bytes() {
        for offset in (0..4).chain(28..SIZE) {
            let mut wire = CALL.encode();
            wire[offset] ^= 1;
            assert_eq!(Packet::decode(wire), None);
        }
        for (offset, byte) in [(4, 0), (4, 5), (5, 0), (5, 3)] {
            let mut wire = CALL.encode();
            wire[offset] = byte;
            assert_eq!(Packet::decode(wire), None);
        }
    }

    #[test]
    fn bounds_fuel_and_only_accepts_it_in_replies() {
        let reply = Packet {
            op: Op::Reply,
            fuel: 50_000,
            ..CALL
        };
        assert_eq!(&reply.encode()[24..28], &[0x50, 0xc3, 0, 0]);
        assert_eq!(Packet::decode(reply.encode()), Some(reply));
        for fuel in [50_001, 65_536, u32::MAX] {
            assert_eq!(Packet::decode(Packet { fuel, ..reply }.encode()), None);
        }
        for op in [Op::Hello, Op::Ready, Op::Call] {
            let seq = u64::from(op == Op::Call);
            let packet = Packet {
                op,
                seq,
                value: 0,
                fuel: 1,
                ..CALL
            };
            assert_eq!(Packet::decode(packet.encode()), None);
        }
    }

    #[test]
    fn rejects_noncanonical_handshakes_and_data() {
        for op in [Op::Hello, Op::Ready] {
            for (seq, value) in [(0, 1), (1, 0)] {
                let packet = Packet {
                    op,
                    seq,
                    value,
                    ..CALL
                };
                assert_eq!(Packet::decode(packet.encode()), None);
            }
        }
        for op in [Op::Call, Op::Reply] {
            let packet = Packet {
                op,
                seq: 0,
                value: 0,
                ..CALL
            };
            assert_eq!(Packet::decode(packet.encode()), None);
            for value in [128, 256, u16::MAX] {
                let packet = Packet {
                    op,
                    value,
                    kind: Kind::Actions,
                    ..CALL
                };
                assert_eq!(Packet::decode(packet.encode()), None);
            }
        }
    }
}
