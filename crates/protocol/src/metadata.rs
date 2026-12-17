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
            5 => slot(&mut input)?,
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

fn slot(input: &mut &[u8]) -> Result<()> {
    match i16::from_be_bytes(take(input)?) {
        -1 => return Ok(()),
        ..=-2 => return Err(Error::Packet),
        _ => skip(input, 3)?, // count and damage
    }
    match byte(input)? {
        0 => Ok(()),
        10 => {
            nbt_string(input)?;
            nbt(input, 10, 64) // Local nesting limit, including the root.
        }
        _ => Err(Error::Packet),
    }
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
