//! Protocol 47 entity metadata and slots:
//! <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
//! Named big-endian NBT: <https://wikivg.booky.dev/NBT> (tags 0–11 in 1.8).
use crate::{Error, MAX_STRING, Result, framing::MAX_DECODED, integer};

/// Validate the entire metadata tail. None means index zero was omitted,
/// so incremental updates must keep the previous flags.
pub fn flags(mut input: &[u8]) -> Result<Option<u8>> {
    if input.len() > MAX_DECODED {
        return Err(Error::FrameSize);
    }
    let mut seen = 0u32;
    let mut flags = None;
    loop {
        let header = byte(&mut input)?;
        if header == 127 {
            return if input.is_empty() {
                Ok(flags)
            } else {
                Err(Error::FrameSize)
            };
        }
        let index = header & 31;
        let kind = header >> 5;
        let bit = 1u32 << index;
        if seen & bit != 0 || (index == 0 && kind != 0) {
            return Err(Error::Packet);
        }
        seen |= bit;
        match kind {
            0 => {
                let value = byte(&mut input)?;
                if index == 0 {
                    flags = Some(value);
                }
            }
            1 => skip(&mut input, 2)?,
            2 | 3 => skip(&mut input, 4)?,
            4 => {
                let len = integer(&mut input, 5)?;
                if !(0..=(4 * MAX_STRING) as i32).contains(&len) {
                    return Err(Error::StringSize);
                }
                let bytes = input.split_off(..len as usize).ok_or(Error::FrameSize)?;
                let text = std::str::from_utf8(bytes).map_err(|_| Error::Packet)?;
                if text.encode_utf16().count() > MAX_STRING {
                    return Err(Error::StringSize);
                }
            }
            5 => {
                item(&mut input)?;
            }
            6 | 7 => skip(&mut input, 12)?,
            _ => return Err(Error::Packet),
        }
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N]> {
    let (head, tail) = input.split_first_chunk().ok_or(Error::FrameSize)?;
    *input = tail;
    Ok(*head)
}

fn byte(input: &mut &[u8]) -> Result<u8> {
    Ok(take::<1>(input)?[0])
}

fn skip(input: &mut &[u8], n: usize) -> Result<()> {
    *input = input.get(n..).ok_or(Error::FrameSize)?;
    Ok(())
}

/// Consume one slot, including its optional NBT, and retain the raw ID, count
/// and damage. Only the ID -1 denotes an empty slot.
pub(crate) fn item(input: &mut &[u8]) -> Result<Option<(i16, i8, i16)>> {
    let id = match i16::from_be_bytes(take(input)?) {
        -1 => return Ok(None),
        ..=-2 => return Err(Error::Packet),
        id => id,
    };
    let count = i8::from_be_bytes(take(input)?);
    let damage = i16::from_be_bytes(take(input)?);
    match byte(input)? {
        0 => {}
        10 => {
            nbt_string(input)?;
            nbt(input, 10, 64)?; // Local nesting limit, including the root.
        }
        _ => return Err(Error::Packet),
    }
    Ok(Some((id, count, damage)))
}

fn nbt_string(input: &mut &[u8]) -> Result<()> {
    let len = u16::from_be_bytes(take(input)?);
    // Modified UTF-8 encodes NUL specially and permits UTF-16 surrogate units.
    let mut bytes = input
        .split_off(..usize::from(len))
        .ok_or(Error::FrameSize)?;
    while !bytes.is_empty() {
        bytes = match bytes {
            [1..=127, rest @ ..]
            | [192, 128, rest @ ..]
            | [194..=223, 128..=191, rest @ ..]
            | [224, 160..=191, 128..=191, rest @ ..]
            | [225..=239, 128..=191, 128..=191, rest @ ..] => rest,
            _ => return Err(Error::Packet),
        };
    }
    Ok(())
}

fn count(input: &mut &[u8]) -> Result<usize> {
    let n = usize::try_from(i32::from_be_bytes(take(input)?)).map_err(|_| Error::FrameSize)?;
    // Each valid list element consumes at least one byte. This also bounds
    // total traversal work by the frame size, even for nested lists.
    if n > input.len() {
        return Err(Error::FrameSize);
    }
    Ok(n)
}

fn nbt(input: &mut &[u8], tag: u8, remaining: u8) -> Result<()> {
    if remaining == 0 {
        return Err(Error::Packet);
    }
    match tag {
        1 => skip(input, 1),
        2 => skip(input, 2),
        3 | 5 => skip(input, 4),
        4 | 6 => skip(input, 8),
        7 | 11 => {
            let n = count(input)?;
            skip(input, if tag == 7 { n } else { n * 4 })
        }
        8 => nbt_string(input),
        9 => {
            let element = byte(input)?;
            let n = count(input)?;
            if element > 11 || (element == 0 && n != 0) {
                return Err(Error::Packet);
            }
            for _ in 0..n {
                nbt(input, element, remaining - 1)?;
            }
            Ok(())
        }
        10 => loop {
            let child = byte(input)?;
            if child == 0 {
                return Ok(());
            }
            nbt_string(input)?;
            nbt(input, child, remaining - 1)?;
        },
        _ => Err(Error::Packet),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_consumes_exactly_one_slot_and_keeps_signed_fields() {
        let mut slots: &[u8] = &[
            255, 255, // empty
            1, 2, 128, 255, 254, 0, // ID 258, count -128, damage -2
            0, 0, 0, 0, 0, 0, // ID zero is distinct from an empty slot
        ];
        assert_eq!(item(&mut slots), Ok(None));
        assert_eq!(item(&mut slots), Ok(Some((258, -128, -2))));
        assert_eq!(item(&mut slots), Ok(Some((0, 0, 0))));
        assert!(slots.is_empty());
    }

    #[test]
    fn item_requires_complete_named_compound_before_next_slot() {
        let bytes = [
            0, 42, 3, 1, 0, 10, 0, 1, b'x', // named compound
            9, 0, 1, b'y', 1, 0, 0, 0, 2, 0, 127, 0, // list of two bytes, end
            255, 255, // next slot
        ];
        for end in 0..bytes.len() - 2 {
            assert_eq!(item(&mut &bytes[..end]), Err(Error::FrameSize), "{end}");
        }
        let mut slots = bytes.as_slice();
        assert_eq!(item(&mut slots), Ok(Some((42, 3, 256))));
        assert_eq!(item(&mut slots), Ok(None));
        assert!(slots.is_empty());
    }

    #[test]
    fn item_rejects_invalid_id_and_malformed_nbt() {
        for mut bytes in [
            &[255, 254][..],                                   // negative ID other than -1
            &[0, 1, 1, 0, 0, 1],                               // non-compound root
            &[0, 1, 1, 0, 0, 10, 0, 0, 8, 0, 0, 0, 1, 192, 0], // bad modified UTF-8
        ] {
            assert_eq!(item(&mut bytes), Err(Error::Packet));
        }
    }
}
