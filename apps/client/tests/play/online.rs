//! One in-memory duplex script, including the plaintext-to-encrypted cutover.
//! The test service has no account, network backend or production registration.
use super::*;
use aes::{Aes128, cipher::KeyIvInit};
use kestrel_client::{
    online::{Account, LocalStream, Player, login_local},
    transport::Step,
};
use rsa::{PrivateKey, pkcs8::EncodePublicKey};
use std::{
    cell::RefCell,
    io::{self, Read},
    net::SocketAddr,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Deny,
    WrongPeer,
    RefuseJoin,
    WrongIdentity,
    Accept,
}

struct Service {
    key: Rc<PrivateKey>,
    mode: Mode,
    writes: Rc<RefCell<Vec<u8>>>,
    joins: usize,
    opens: usize,
}
struct Channel {
    key: Rc<PrivateKey>,
    mode: Mode,
    writes: Rc<RefCell<Vec<u8>>>,
    reads: io::Cursor<Vec<u8>>,
    flushes: usize,
    play: bool,
}
const NAME: &str = "Test_123";
const SUCCESS: &[u8] = b"\x02\x2400112233-4455-4677-8899-aabbccddeeff\x08Test_123";
const UUID: [u8; 16] = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();

impl Account for Service {
    type Channel = Channel;
    fn authorize(&mut self, _: Instant) -> Result<Player, Error> {
        if self.mode == Mode::Deny {
            return Err(Error::Authorization);
        }
        Ok(Player {
            uuid: UUID,
            name: NAME.into(),
        })
    }
    fn open(&mut self, address: SocketAddr, _: Instant) -> Result<Channel, Error> {
        assert_eq!(address.to_string(), "127.0.0.1:25565");
        self.opens += 1;
        Ok(Channel {
            key: self.key.clone(),
            mode: self.mode,
            writes: self.writes.clone(),
            reads: io::Cursor::default(),
            flushes: 0,
            play: false,
        })
    }
    fn join(&mut self, player: &Player, hash: &str, _: Instant) -> Result<(), Error> {
        self.joins += 1;
        assert_eq!((player.uuid, player.name.as_str()), (UUID, NAME));
        assert!(self.writes.borrow().is_empty());
        assert!(!hash.is_empty() && hash.len() <= 41);
        if self.mode == Mode::RefuseJoin {
            return Err(Error::Authorization);
        }
        Ok(())
    }
}
impl LocalStream for Channel {
    fn peer(&self) -> io::Result<SocketAddr> {
        Ok(if self.mode == Mode::WrongPeer {
            "127.0.0.1:25566"
        } else {
            "127.0.0.1:25565"
        }
        .parse()
        .unwrap())
    }
    fn set_limit(&mut self, d: Duration) -> io::Result<()> {
        assert!(!self.play && !d.is_zero());
        Ok(())
    }
    fn start_play(&mut self) -> io::Result<()> {
        assert_eq!(self.flushes, 2);
        self.play = true;
        Ok(())
    }
}
impl Read for Channel {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let limit = b.len().min(if self.play { 13 } else { 3 });
        self.reads.read(&mut b[..limit])
    }
}
impl Write for Channel {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = b.len().min(7);
        self.writes.borrow_mut().extend_from_slice(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        let mut bytes = self.writes.borrow_mut();
        self.flushes += 1;
        match self.flushes {
            1 => {
                assert_eq!(
                    *bytes,
                    kestrel_protocol::login::LoginStart::new(NAME)
                        .unwrap()
                        .bytes()
                );
                bytes.clear();
                let der = self.key.to_public_key().to_public_key_der().unwrap();
                let challenge = [
                    vec![1, 0],
                    sized(der.as_bytes().len()),
                    der.as_bytes().to_vec(),
                    vec![4, 1, 2, 3, 4],
                ]
                .concat();
                self.reads = io::Cursor::new(frame(&challenge));
            }
            2 => {
                assert_eq!(bytes.len(), 263);
                assert_eq!(
                    self.key.pkcs1v15_decrypt(&bytes[135..]).unwrap(),
                    [1, 2, 3, 4]
                );
                let key: [u8; 16] = self
                    .key
                    .pkcs1v15_decrypt(&bytes[5..133])
                    .unwrap()
                    .try_into()
                    .unwrap();
                let mut success = SUCCESS.to_vec();
                if self.mode == Mode::WrongIdentity {
                    *success.last_mut().unwrap() = b'4';
                }
                let mut payload = [
                    frame(&[3, 0]),
                    zipped(&success),
                    zipped(JOIN),
                    zipped(&correction([-8.5, 3., 20.], 180., 0)),
                    zipped(&bulk()),
                    zipped(&[0, 42]),
                    zipped(BYE),
                ]
                .concat();
                cfb8::Encryptor::<Aes128>::new((&key).into(), (&key).into()).encrypt(&mut payload);
                self.reads = io::Cursor::new(payload);
            }
            _ => assert!(self.play),
        }
        Ok(())
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_login_to_render_with_auth_denials() {
    let mut h = Harness::new(true);
    let empty = h.center();
    let key = Rc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap());
    let mut previous_key = None;
    for mode in [
        Mode::Deny,
        Mode::WrongPeer,
        Mode::RefuseJoin,
        Mode::WrongIdentity,
        Mode::Accept,
        Mode::Accept,
    ] {
        let mut svc = Service {
            key: key.clone(),
            mode,
            writes: Default::default(),
            joins: 0,
            opens: 0,
        };
        let epoch = h.scene.epoch();
        assert!(matches!(
            login_local(&mut h.scene, &mut svc, Instant::now()),
            Err(Error::Timeout)
        ));
        assert_eq!(svc.opens, 0);
        let login = login_local(
            &mut h.scene,
            &mut svc,
            Instant::now() + Duration::from_secs(10),
        );
        assert_eq!(svc.opens, usize::from(mode != Mode::Deny));
        assert_eq!(
            svc.joins,
            usize::from(!matches!(mode, Mode::Deny | Mode::WrongPeer))
        );
        if mode != Mode::Accept {
            assert!(h.scene.is_current(&epoch));
            if mode == Mode::WrongIdentity {
                assert!(matches!(
                    login,
                    Err(Error::Wire(kestrel_protocol::Error::Packet))
                ));
            } else {
                assert!(matches!(login, Err(Error::Authorization)));
                assert!(svc.writes.borrow().is_empty());
            }
            continue;
        }
        let mut pump = login.unwrap();
        assert!(!h.scene.is_current(&epoch));
        let mut events = vec![];
        for _ in 0..512 {
            if let Step::Event(event) = pump.poll(&mut h.scene, Instant::now()).unwrap() {
                events.push(event);
                if event == Event::Terrain {
                    let session = pump.session(&h.scene).unwrap();
                    assert_eq!(session.view().state(POS), Some(16));
                    h.camera = session.camera(1.5, 1., 128.).unwrap();
                    let progress = pump
                        .publish(&mut h.scene, 32, material, &h.palette)
                        .unwrap();
                    assert_eq!(progress.pending, 0);
                    let pixel = h.center();
                    assert!(pixel[0] > 100 && pixel[1] == 0 && pixel[2] == 0);
                }
                if event == Event::Disconnect {
                    break;
                }
            }
        }
        assert!(matches!(
            events.as_slice(),
            [
                Event::Join(_),
                Event::Correction,
                Event::Terrain,
                Event::KeepAlive(42),
                Event::Disconnect
            ]
        ));
        assert_eq!(h.center(), empty);
        let mut bytes = svc.writes.borrow_mut();
        let secret: [u8; 16] = key
            .pkcs1v15_decrypt(&bytes[5..133])
            .unwrap()
            .try_into()
            .unwrap();
        assert!(previous_key.replace(secret) != Some(secret));
        let response = &mut bytes[263..];
        cfb8::Decryptor::<Aes128>::new((&secret).into(), (&secret).into()).decrypt(response);
        let mut input = &response[..];
        let framing = Framing::negotiated(&[0]).unwrap();
        let first = framing.read(&mut input).unwrap();
        assert_eq!(first.id(), 6);
        assert_eq!(first.payload(), &correction([-8.5, 3., 20.], 180., 0)[1..]);
        let second = framing.read(&mut input).unwrap();
        assert_eq!((second.id(), second.number()), (0, Ok(42)));
        assert!(input.is_empty());
    }
}
