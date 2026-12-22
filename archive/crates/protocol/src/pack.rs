//! Protocol 47 play-state resource pack offers. The URL never leaves this parser.
//! <https://raw.githubusercontent.com/PrismarineJS/minecraft-data/master/data/pc/1.8/proto.yml>
use crate::{Error, MAX_STRING, Result, framing::Framing, integer, put};

pub(crate) fn string<'a>(input: &mut &'a [u8], units: usize) -> Result<&'a [u8]> {
    let len = usize::try_from(integer(input, 5)?).map_err(|_| Error::StringSize)?;
    // Four-byte UTF-8 characters consume two UTF-16 code units.
    if len > units * 3 {
        return Err(Error::StringSize);
    }
    let bytes = input.split_off(..len).ok_or(Error::FrameSize)?;
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Packet)?;
    if text.encode_utf16().count() > units {
        return Err(Error::StringSize);
    }
    Ok(bytes)
}

impl Framing {
    /// Answer a 0x48 payload without granting any resource access.
    /// 1.8.X Resource Pack Status: <https://protocol.griefergames.dev/version/1.8.X>
    pub fn decline_pack(self, mut payload: &[u8]) -> Result<Vec<u8>> {
        string(&mut payload, MAX_STRING)?;
        let hash = string(&mut payload, 40)?;
        if !payload.is_empty() {
            return Err(Error::FrameSize);
        }
        let mut body = Vec::with_capacity(3 + hash.len());
        body.push(0x19);
        put(&mut body, hash.len() as i32);
        body.extend_from_slice(hash);
        body.push(1); // Declined
        self.encode_body(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(url: &str, hash: &str) -> Vec<u8> {
        let mut payload = Vec::new();
        for text in [url, hash] {
            put(&mut payload, text.len() as i32);
            payload.extend_from_slice(text.as_bytes());
        }
        payload
    }

    #[test]
    fn decline_echoes_only_the_opaque_hash() {
        for hash in ["", "Private\0 xYz", &"山".repeat(40)] {
            let mut expected = vec![hash.len() as u8];
            expected.extend_from_slice(hash.as_bytes());
            expected.push(1);
            for framing in [Framing::default(), Framing::negotiated(&[0]).unwrap()] {
                let reply = framing
                    .decline_pack(&offer("level://private", hash))
                    .unwrap();
                let mut input = reply.as_slice();
                let packet = framing.read(&mut input).unwrap();
                assert_eq!(packet.id(), 0x19);
                assert_eq!(packet.payload(), expected);
                assert!(input.is_empty());
            }
        }
    }

    #[test]
    fn both_fields_use_utf16_limits() {
        let f = Framing::default();
        let url = "山".repeat(32_767);
        f.decline_pack(&offer(&url, "")).unwrap();
        let url = "🦅".repeat(16_383) + "x";
        let hash = "🦅".repeat(20);
        f.decline_pack(&offer(&url, &hash)).unwrap();
        assert_eq!(
            f.decline_pack(&offer(&(url + "x"), "")),
            Err(Error::StringSize)
        );
        assert_eq!(
            f.decline_pack(&offer("", &(hash + "x"))),
            Err(Error::StringSize)
        );
    }

    #[test]
    fn rejects_truncation_trailing_data_and_malformed_fields() {
        let f = Framing::default();
        let mut payload = offer("url", "hash");
        for end in 0..payload.len() {
            assert!(f.decline_pack(&payload[..end]).is_err());
        }
        payload.push(0);
        assert_eq!(f.decline_pack(&payload), Err(Error::FrameSize));
        for malformed in [&[1, 0xff][..], &[0xff, 0xff, 0xff, 0xff, 0x0f], &[0x80; 5]] {
            assert!(f.decline_pack(&[malformed, &[0]].concat()).is_err());
            assert!(f.decline_pack(&[&[0], malformed].concat()).is_err());
        }
    }
}
