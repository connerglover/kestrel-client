//! Protocol 47 clientbound inventory payloads, without packet ID or framing.
//! Wire fields follow the 1.8 schema used by [crate::metadata]. We assume the
//! stock player window has 45 slots, including hotbar slots 36 through 44.
//! Other containers are validated but never projected onto the player window.

use crate::{Error, Result, framing::MAX_DECODED, metadata};

/// Full player window, including crafting, armor, storage and hotbar slots.
pub const PLAYER_SLOTS: usize = 45;

/// Raw wire values for presentation. A validated tag is discarded. Stack
/// limits and damage meanings depend on the item and are not inferred here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: i16,
    pub count: i8,
    pub damage: i16,
}

fn stack(input: &mut &[u8]) -> Result<Option<Stack>> {
    Ok(metadata::item(input)?.map(|(id, count, damage)| Stack { id, count, damage }))
}

/// Held Item Change (0x09) uses a zero-based hotbar index, not a window slot.
pub fn held(payload: &[u8]) -> Result<u8> {
    match payload {
        &[slot @ 0..=8] => Ok(slot),
        [_] => Err(Error::Packet),
        _ => Err(Error::FrameSize),
    }
}

// The signed short following the window ID is a count or a slot index.
fn header(payload: &[u8]) -> Result<(u8, i16, &[u8])> {
    if payload.len() > MAX_DECODED {
        return Err(Error::FrameSize);
    }
    let (&[id, hi, lo], rest) = payload.split_first_chunk().ok_or(Error::FrameSize)?;
    Ok((id, i16::from_be_bytes([hi, lo]), rest))
}

/// Window Items (0x30) has an unsigned window ID. Validate every slot
/// before returning a replacement, even for a snapshot we will discard.
/// Nonplayer counts are bounded by the signed short and the remaining bytes,
/// without allocating storage proportional to the server's count.
pub fn window(payload: &[u8]) -> Result<Option<[Option<Stack>; PLAYER_SLOTS]>> {
    let (id, count, mut input) = header(payload)?;
    let count = usize::try_from(count).map_err(|_| Error::Packet)?;
    if id == 0 && count != PLAYER_SLOTS {
        return Err(Error::Packet);
    }
    if count > input.len() / 2 {
        return Err(Error::FrameSize);
    }
    let slots = if id == 0 {
        let mut slots = [None; PLAYER_SLOTS];
        for slot in &mut slots {
            *slot = stack(&mut input)?;
        }
        Some(slots)
    } else {
        for _ in 0..count {
            metadata::item(&mut input)?;
        }
        None
    };
    if !input.is_empty() {
        return Err(Error::FrameSize);
    }
    Ok(slots)
}

/// Set Slot (0x2f). Only the pair (-1, -1) denotes the cursor. Other
/// negative window IDs are outside this stock 1.8.9 subset. For a positive
/// window ID we can check the index sign but do not know the container size.
pub fn set(payload: &[u8]) -> Result<Option<(usize, Option<Stack>)>> {
    let (id, index, mut input) = header(payload)?;
    let item = stack(&mut input)?;
    if !input.is_empty() {
        return Err(Error::FrameSize);
    }
    match (id as i8, index) {
        (0, 0..) if (index as usize) < PLAYER_SLOTS => Ok(Some((index as usize, item))),
        (-1, -1) | (1.., 0..) => Ok(None),
        _ => Err(Error::Packet),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEM: [u8; 9] = [1, 2, 7, 0, 11, 10, 0, 0, 0]; // Empty compound tag.
    const STACK: Stack = Stack {
        id: 258,
        count: 7,
        damage: 11,
    };

    #[test]
    fn held_is_one_hotbar_byte() {
        for i in 0..=8 {
            assert_eq!(held(&[i]), Ok(i));
        }
        for bad in [&[][..], &[9], &[36], &[255], &[0, 8]] {
            assert!(held(bad).is_err());
        }
    }

    #[test]
    fn player_snapshot_is_complete_and_in_wire_order() {
        let mut bytes = vec![0, 0, 45];
        let mut expected = [None; PLAYER_SLOTS];
        for (index, slot) in expected.iter_mut().enumerate() {
            if matches!(index, 0 | 36 | 44) {
                bytes.extend(ITEM);
                *slot = Some(STACK);
            } else {
                bytes.extend([255, 255]);
            }
        }
        assert_eq!(window(&bytes), Ok(Some(expected)));
        for end in 0..bytes.len() {
            assert!(window(&bytes[..end]).is_err());
        }
        bytes.push(0);
        assert_eq!(window(&bytes), Err(Error::FrameSize));
        for count in [0, 44, 46] {
            let mut wrong = vec![0, 0, count];
            wrong.resize(3 + 2 * usize::from(count), 255);
            assert_eq!(window(&wrong), Err(Error::Packet));
        }
    }

    #[test]
    fn player_set_distinguishes_a_clear_from_an_unrelated_update() {
        let mut bytes = vec![0, 0, 44];
        bytes.extend(ITEM);
        assert_eq!(set(&bytes), Ok(Some((44, Some(STACK)))));
        assert_eq!(set(&[0, 0, 0, 255, 255]), Ok(Some((0, None))));
        for end in 0..bytes.len() {
            assert!(set(&bytes[..end]).is_err());
        }
        bytes.push(0);
        assert_eq!(set(&bytes), Err(Error::FrameSize));
        for (id, index) in [(0, 45_i16), (0, -1), (1, -1), (255, 0), (254, 0)] {
            let [hi, lo] = index.to_be_bytes();
            assert_eq!(set(&[id, hi, lo, 255, 255]), Err(Error::Packet));
        }
    }

    #[test]
    fn unrelated_windows_and_cursor_still_require_exact_valid_items() {
        let mut bytes = vec![2, 0, 1];
        bytes.extend(ITEM);
        assert_eq!(window(&bytes), Ok(None));
        assert_eq!(set(&bytes), Ok(None));
        bytes.push(0);
        assert_eq!(window(&bytes), Err(Error::FrameSize));
        assert_eq!(set(&bytes), Err(Error::FrameSize));
        bytes.pop();
        bytes.pop(); // Missing compound terminator.
        assert!(window(&bytes).is_err());
        assert!(set(&bytes).is_err());
        assert_eq!(set(&[255; 5]), Ok(None));
        assert!(set(&[255; 4]).is_err());
        assert!(window(&[1, 255, 255]).is_err());
        assert!(window(&[1, 127, 255, 255, 255]).is_err());
        let huge = vec![0; MAX_DECODED + 1];
        assert_eq!(window(&huge), Err(Error::FrameSize));
        assert_eq!(set(&huge), Err(Error::FrameSize));
    }
}
