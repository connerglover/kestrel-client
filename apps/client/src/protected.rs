//! Protocol 47 uses continuous AES-128-CFB8 in each direction, including
//! packet lengths. It provides no integrity check. Keep all decoder limits.
use aes::{
    Aes128,
    cipher::{IvState, KeyIvInit, SetIvState},
};
use std::io::{self, ErrorKind, Read, Write};
use zeroize::Zeroizing;

const CAPACITY: usize = 4096;

/// Each write reports only the prefix accepted by the transport. A pending
/// frame can still be cancelled until the first byte has been accepted.
pub struct Protected<T> {
    inner: T,
    receive: cfb8::Decryptor<Aes128>,
    send: cfb8::Encryptor<Aes128>,
    ciphertext: Box<[u8; CAPACITY]>,
}

impl<T> Protected<T> {
    pub(crate) fn new(inner: T, secret: &[u8; 16]) -> Self {
        // Borrow the same initial key and IV. Both ciphers zeroize on drop.
        Self {
            inner,
            receive: cfb8::Decryptor::new(secret.into(), secret.into()),
            send: cfb8::Encryptor::new(secret.into(), secret.into()),
            ciphertext: Box::new([0; CAPACITY]),
        }
    }

    /// For transport configuration only. Raw I/O would desynchronize CFB8.
    pub(crate) fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}

impl<T: Read> Read for Protected<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let received = buf.get_mut(..n).ok_or(ErrorKind::InvalidData)?;
        self.receive.decrypt(received);
        Ok(n)
    }
}

impl<T: Write> Write for Protected<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // The initial IV contains the session secret. Restore it on a stall,
        // or advance by exactly the accepted prefix after a short write.
        let before = Zeroizing::new(self.send.iv_state());
        let n = buf.len().min(CAPACITY);
        self.send
            .encrypt_b2b(&buf[..n], &mut self.ciphertext[..n])
            .map_err(|_| ErrorKind::InvalidInput)?;
        let result = self.inner.write(&self.ciphertext[..n]);
        if matches!(result, Ok(sent) if sent == n) {
            return result;
        }
        self.send.set_iv(&before);
        let sent = result?;
        if sent > n {
            return Err(ErrorKind::InvalidData.into());
        }
        self.send
            .encrypt_b2b(&buf[..sent], &mut self.ciphertext[..sent])
            .map_err(|_| ErrorKind::InvalidInput)?;
        Ok(sent)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    // OpenSSL enc -aes-128-cfb8 with -K and -iv set to hex(KEY),
    // input bytes 00 through 1f inclusive.
    const WIRE: [u8; 32] = [
        0x0a, 0x22, 0xf7, 0x96, 0xe1, 0xb9, 0x3e, 0x90, 0x32, 0xcf, 0xf8, 0x04, 0x83, 0x8a, 0xdf,
        0xc3, 0xa5, 0xe4, 0xb3, 0xff, 0xdd, 0x47, 0x10, 0x85, 0x75, 0x53, 0x3e, 0x67, 0x2e, 0xf5,
        0xd8, 0xef,
    ];

    #[derive(Default)]
    struct Duplex {
        offset: usize,
        sent: Vec<u8>,
        blocked: bool,
        write_limit: Option<usize>,
        flushes: usize,
    }

    impl Read for Duplex {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.blocked {
                return Err(ErrorKind::WouldBlock.into());
            }
            let n = (&WIRE[self.offset..]).read(buf)?;
            self.offset += n;
            Ok(n)
        }
    }

    impl Write for Duplex {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.blocked {
                return Err(ErrorKind::WouldBlock.into());
            }
            let n = buf.len().min(self.write_limit.unwrap_or(usize::MAX));
            self.sent.write(&buf[..n])
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushes += 1;
            if self.flushes == 1 {
                return Err(ErrorKind::Interrupted.into());
            }
            Ok(())
        }
    }

    #[test]
    fn independent_directions_survive_fragmentation_and_backpressure() {
        let mut stream = Protected::new(Duplex::default(), &KEY);
        let plain: Vec<_> = (0..32).collect();
        let mut decoded = [0; 32];
        stream.read_exact(&mut decoded[..1]).unwrap();
        stream.inner_mut().blocked = true;
        assert_eq!(
            stream.write(&[255; 17]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert_eq!(stream.write(&[]).unwrap(), 0);
        assert_eq!(
            stream.read(&mut decoded).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert!(stream.inner.sent.is_empty());
        assert_eq!(stream.flush().unwrap_err().kind(), ErrorKind::Interrupted);
        assert!(stream.inner.sent.is_empty());

        stream.inner_mut().blocked = false;
        stream.inner_mut().write_limit = Some(3);
        assert_eq!(stream.write(&plain).unwrap(), 3);
        assert_eq!(stream.inner.sent, WIRE[..3]);
        stream.inner_mut().blocked = true;
        assert_eq!(
            stream.write(&plain[3..]).unwrap_err().kind(),
            ErrorKind::WouldBlock
        );
        assert_eq!(stream.inner.sent, WIRE[..3]);
        stream.inner_mut().blocked = false;
        stream.inner_mut().write_limit = Some(0);
        assert_eq!(stream.write(&[255; 17]).unwrap(), 0);
        assert_eq!(stream.inner.sent, WIRE[..3]);

        stream.inner_mut().write_limit = Some(3);
        stream.write_all(&plain[3..]).unwrap();
        stream.flush().unwrap();
        stream.read_exact(&mut decoded[1..]).unwrap();
        assert_eq!(stream.read(&mut decoded).unwrap(), 0);
        assert_eq!(decoded.as_slice(), plain);
        assert_eq!(stream.inner.sent, WIRE);
        assert_eq!(stream.inner.flushes, 2);
    }

    #[test]
    fn bounded_writes_preserve_the_stream_across_capacity_and_write_zero() {
        let plain = vec![19; CAPACITY * 2 + 7];
        let mut wire = vec![0; plain.len()];
        {
            let mut stream = Protected::new(&mut wire[..11], &KEY);
            assert_eq!(stream.write(&plain).unwrap(), 11);
            assert_eq!(stream.write(&plain[11..]).unwrap(), 0);
            stream.flush().unwrap();
        }
        assert_ne!(&wire[..11], &plain[..11]);

        let mut stream = Protected::new(Vec::new(), &KEY);
        assert_eq!(stream.write(&plain).unwrap(), CAPACITY);
        assert_eq!(stream.write(&plain[CAPACITY..]).unwrap(), CAPACITY);
        assert_eq!(stream.write(&plain[CAPACITY * 2..]).unwrap(), 7);
        stream.flush().unwrap();
        assert_eq!(stream.inner[..11], wire[..11]);
        let mut reader = Protected::new(stream.inner.as_slice(), &KEY);
        reader.read_exact(&mut wire).unwrap();
        assert_eq!(wire, plain);
    }
}
