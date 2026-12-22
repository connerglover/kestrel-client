//! Stock protocol 47 only. The caller must authorize the join before writing.
//! <https://c4k3.github.io/wiki.vg/Protocol_Encryption.html>

use crate::Error;
use kestrel_protocol::login::Challenge;
use rsa::{PublicKey, pkcs8::DecodePublicKey, traits::PublicKeyParts};
use sha1::{Digest, Sha1};
use std::fmt::Write;
use zeroize::Zeroizing;

pub(crate) struct Prepared {
    pub(crate) secret: Zeroizing<[u8; 16]>,
    pub(crate) server_hash: Zeroizing<String>,
    pub(crate) response: Vec<u8>,
}

pub(crate) fn prepare(challenge: Challenge) -> Result<Prepared, Error> {
    let der = challenge.public_key_bytes();
    let key = PublicKey::from_public_key_der(der).map_err(|_| Error::Challenge)?;
    if key.n().bit_width() != 1024 || key.e_bytes().as_ref() != [1, 0, 1] {
        return Err(Error::Challenge);
    }

    let mut secret = Zeroizing::new([0; 16]);
    getrandom::fill(&mut *secret).map_err(|_| Error::Challenge)?;
    // LoginStart already enforces the empty server ID. Hash the exact SPKI.
    let digest = Sha1::new()
        .chain_update(&secret[..])
        .chain_update(der)
        .finalize();
    let server_hash = signed_hex(digest.into());

    // Fixed 1024-bit key: VarInt(261), packet ID 1, two VarInt(128) fields.
    let mut response = Vec::with_capacity(263);
    response.extend_from_slice(&[0x85, 2, 1]);
    for field in [&secret[..], challenge.verify_token()] {
        let ciphertext = key.pkcs1v15_encrypt(field).map_err(|_| Error::Challenge)?;
        response.extend_from_slice(&[0x80, 1]);
        response.extend_from_slice(&ciphertext);
    }
    Ok(Prepared {
        secret,
        server_hash,
        response,
    })
}

// Java BigInteger(byte[]).toString(16) treats the digest as signed big-endian.
fn signed_hex(bytes: [u8; 20]) -> Zeroizing<String> {
    let mut magnitude = Zeroizing::new(bytes);
    let mut result = Zeroizing::new(String::with_capacity(41));
    if magnitude[0] & 0x80 != 0 {
        result.push('-');
        let mut carry = true;
        for byte in magnitude.iter_mut().rev() {
            (*byte, carry) = (!*byte).overflowing_add(u8::from(carry));
        }
    }
    let mut digits = magnitude.iter().skip_while(|&&v| v == 0);
    write!(result, "{:x}", digits.next().unwrap_or(&0)).unwrap();
    for byte in digits {
        write!(result, "{byte:02x}").unwrap();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_protocol::login::{LoginStart, Reply};
    use rsa::{PrivateKey, pkcs8::EncodePublicKey};

    #[test]
    fn signed_digest_vectors() {
        assert_eq!(signed_hex([0; 20]).as_str(), "0");
        assert_eq!(signed_hex([255; 20]).as_str(), "-1");
        let mut carry = [255; 20];
        carry[19] = 0;
        assert_eq!(signed_hex(carry).as_str(), "-100");
        for (name, expected) in [
            ("Notch", "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"),
            ("jeb_", "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"),
            ("simon", "88e16a1019277b15d58faf0541e11910eb756f6"),
        ] {
            assert_eq!(signed_hex(Sha1::digest(name).into()).as_str(), expected);
        }
    }

    fn challenge(der: &[u8]) -> Challenge {
        assert_eq!(der.len(), 162);
        let mut wire = vec![0xab, 1, 1, 0, 0xa2, 1];
        wire.extend_from_slice(der);
        wire.extend_from_slice(&[4, 0, 128, 255, 1]);
        let Reply::Challenge(value) = LoginStart::new("Fixture")
            .unwrap()
            .read_response(&mut wire.as_slice())
            .unwrap()
        else {
            panic!()
        };
        value
    }

    #[test]
    fn stock_exchange_round_trip() {
        let private = PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap();
        let document = private.to_public_key().to_public_key_der().unwrap();
        let der = document.as_bytes();
        let first = prepare(challenge(der)).unwrap();
        let second = prepare(challenge(der)).unwrap();
        assert!(first.secret != second.secret);
        let packet = first.response;
        assert_eq!(packet.len(), 263);
        assert_eq!(&packet[..5], &[0x85, 2, 1, 0x80, 1]);
        assert_eq!(&packet[133..135], &[0x80, 1]);
        let secret = private.pkcs1v15_decrypt(&packet[5..133]).unwrap();
        assert!(secret == *first.secret);
        assert_eq!(
            private.pkcs1v15_decrypt(&packet[135..]).unwrap(),
            [0, 128, 255, 1]
        );
        let digest = Sha1::digest([secret.as_slice(), der].concat());
        assert!(first.server_hash == signed_hex(digest.into()));

        let mut altered = der.to_vec();
        altered[28] = 1; // Replace the DER sign pad to encode a 1025-bit modulus.
        assert_eq!(
            PublicKey::from_public_key_der(&altered)
                .unwrap()
                .n()
                .bit_width(),
            1025
        );
        assert!(matches!(
            prepare(challenge(&altered)),
            Err(Error::Challenge)
        ));
        altered.copy_from_slice(der);
        altered[161] = 3;
        assert!(matches!(
            prepare(challenge(&altered)),
            Err(Error::Challenge)
        ));
        assert!(matches!(
            prepare(challenge(&[0; 162])),
            Err(Error::Challenge)
        ));
    }
}
