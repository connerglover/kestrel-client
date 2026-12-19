//! Protocol 47 clientbound inventory payloads, without packet ID or framing.
//! Wire fields follow the 1.8 schema used by [crate::metadata]. We assume the
//! stock player window has 45 slots, including hotbar slots 36 through 44.
//! Other containers are validated but never projected onto the player window.

use crate::{Error, MAX_STRING, Result, framing::MAX_DECODED, metadata, pack::string};

/// Full player window, including crafting, armor, storage and hotbar slots.
pub const PLAYER_SLOTS: usize = 45;

/// Presentation summary only. This omits the validated tag retained by
/// [`WireStack`]. Stack limits and damage meanings depend on the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    pub id: i16,
    pub count: i8,
    pub damage: i16,
}

/// One validated, nonempty slot borrowed from a packet. Keep the encoded
/// fields private so a presentation summary cannot be sent as a real item.
#[derive(Clone, Copy)]
pub struct WireStack<'a> {
    summary: Stack,
    bytes: &'a [u8],
}

impl WireStack<'_> {
    pub fn summary(&self) -> Stack {
        self.summary
    }

    /// ID, count, damage and the complete tag (or absent-tag marker).
    pub fn bytes(&self) -> &[u8] {
        self.bytes
    }

    /// Retain just this slot after the incoming packet is released.
    pub fn to_owned_stack(&self) -> OwnedStack {
        OwnedStack {
            summary: self.summary,
            bytes: self.bytes.into(),
        }
    }
}

/// Exact slot contents retained by the trusted client. Neither representation
/// implements Debug because the server may include private text in the tag.
pub struct OwnedStack {
    summary: Stack,
    bytes: Box<[u8]>,
}

impl OwnedStack {
    pub fn as_wire(&self) -> WireStack<'_> {
        WireStack {
            summary: self.summary,
            bytes: &self.bytes,
        }
    }
}

fn stack<'a>(input: &mut &'a [u8]) -> Result<Option<WireStack<'a>>> {
    let start = *input;
    Ok(metadata::item(input)?.map(|(id, count, damage)| WireStack {
        summary: Stack { id, count, damage },
        bytes: &start[..start.len() - input.len()],
    }))
}

/// Held Item Change (0x09) uses a zero-based hotbar index, not a window slot.
pub fn held(payload: &[u8]) -> Result<u8> {
    match payload {
        &[slot @ 0..=8] => Ok(slot),
        [_] => Err(Error::Packet),
        _ => Err(Error::FrameSize),
    }
}

/// Open Window (0x2d). Only retain the container ID after validating the
/// complete envelope. Do not render title text or infer a player slot map.
pub fn open_window(payload: &[u8]) -> Result<u8> {
    let (&id, mut rest) = payload.split_first().ok_or(Error::FrameSize)?;
    if id == 0 {
        return Err(Error::Packet);
    }
    let kind = string(&mut rest, 32)?;
    if kind.is_empty() {
        return Err(Error::Packet);
    }
    let title = string(&mut rest, MAX_STRING)?;
    match serde_json::from_slice(title).map_err(|_| Error::Json)? {
        serde_json::Value::String(_) | serde_json::Value::Object(_) => {}
        serde_json::Value::Array(parts) if !parts.is_empty() => {}
        _ => return Err(Error::Json),
    }
    // The slot count is one unsigned byte and can be zero. Only a horse
    // window carries an additional signed 32-bit entity ID.
    let expected = if kind == b"EntityHorse" { 5 } else { 1 };
    if rest.len() != expected {
        return Err(Error::FrameSize);
    }
    Ok(id)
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
    Ok(window_wire(payload)?.map(|slots| slots.map(|slot| slot.map(|item| item.summary()))))
}

/// Like [`window`], retaining a borrow of each occupied slot's wire bytes.
pub fn window_wire(payload: &[u8]) -> Result<Option<[Option<WireStack<'_>>; PLAYER_SLOTS]>> {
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
    Ok(set_wire(payload)?.map(|(index, slot)| (index, slot.map(|item| item.summary()))))
}

/// Like [`set`], retaining a borrow of the occupied slot's wire bytes.
pub fn set_wire(payload: &[u8]) -> Result<Option<(usize, Option<WireStack<'_>>)>> {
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

    fn open(kind: &[u8], title: &[u8], slots: u8) -> Vec<u8> {
        let mut payload = vec![7];
        for field in [kind, title] {
            crate::put(&mut payload, field.len() as i32);
            payload.extend_from_slice(field);
        }
        payload.push(slots);
        payload
    }

    #[test]
    fn open_window_requires_exact_fields_and_conditional_horse_id() {
        let title = br#"{"translate":"container.chest"}"#;
        let chest = open(b"minecraft:chest", title, 27);
        let mut horse = open(b"EntityHorse", br#""Horse""#, 2);
        horse.extend(42_i32.to_be_bytes());
        for mut bytes in [chest, horse] {
            assert_eq!(open_window(&bytes), Ok(7));
            for end in 0..bytes.len() {
                assert!(open_window(&bytes[..end]).is_err(), "{end}");
            }
            bytes.extend(1_i32.to_be_bytes());
            assert!(open_window(&bytes).is_err());
        }
        let mut crafting = open(b"minecraft:crafting_table", br#""Crafting""#, 0);
        assert_eq!(open_window(&crafting), Ok(7));
        crafting[0] = 0;
        assert!(open_window(&crafting).is_err());
    }

    #[test]
    fn open_window_rejects_malformed_type_and_title() {
        for kind in [&b""[..], &[255], &[b'a'; 33]] {
            assert!(open_window(&open(kind, br#""Title""#, 9)).is_err());
        }
        for title in [
            &b""[..],
            &[255],
            b"{",
            b"null",
            br#""a" "b""#,
            &[b'a'; crate::MAX_STRING + 1],
        ] {
            assert!(open_window(&open(b"minecraft:chest", title, 27)).is_err());
        }
    }

    #[test]
    fn wire_snapshot_borrows_each_slot_without_neighbors() {
        let plain = [1, 2, 7, 0, 11, 0];
        let mut bytes = vec![0, 0, 45];
        bytes.extend(ITEM);
        bytes.extend(plain);
        bytes.resize(bytes.len() + 2 * (PLAYER_SLOTS - 2), 255);
        let slots = window_wire(&bytes).unwrap().unwrap();
        let (tagged, untagged) = (slots[0].unwrap(), slots[1].unwrap());
        assert_eq!(tagged.summary(), STACK);
        assert_eq!(untagged.summary(), STACK);
        let end = 3 + ITEM.len();
        assert!(std::ptr::eq(tagged.bytes(), &bytes[3..end]));
        assert!(std::ptr::eq(
            untagged.bytes(),
            &bytes[end..end + plain.len()]
        ));
        assert!(slots[2..].iter().all(Option::is_none));
        bytes.pop();
        assert!(window_wire(&bytes).is_err());
    }

    #[test]
    fn wire_update_retains_named_tag_after_packet_reuse() {
        let item = [
            1, 2, 7, 0, 11, 10, 0, 1, b'x', // named compound
            8, 0, 1, b'y', 0, 2, 192, 128, 0, // modified UTF-8 NUL and end
        ];
        let mut bytes = vec![0, 0, 36];
        bytes.extend(item);
        let (index, slot) = set_wire(&bytes).unwrap().unwrap();
        assert_eq!(index, 36);
        let wire = slot.unwrap();
        assert!(std::ptr::eq(wire.bytes(), &bytes[3..]));
        let retained = wire.to_owned_stack();
        bytes.fill(0);
        assert_eq!(retained.as_wire().summary(), STACK);
        assert_eq!(retained.as_wire().bytes(), item);
        assert!(matches!(
            set_wire(&[0, 0, 36, 255, 255]),
            Ok(Some((36, None)))
        ));
        assert!(matches!(set_wire(&[255; 5]), Ok(None)));
    }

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
