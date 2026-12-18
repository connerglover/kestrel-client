//! One in-memory duplex script, including the plaintext-to-encrypted cutover.
//! The test service has no account, network backend or production registration.
use super::*;
#[path = "account.rs"]
mod account;
#[path = "expiry.rs"]
mod expiry;
#[path = "join_settings.rs"]
mod join_settings;
#[path = "sky_transport.rs"]
mod sky_transport;
#[path = "viewport.rs"]
mod viewport;
use aes::{Aes128, cipher::KeyIvInit};
use kestrel_client::{controls::Key, transport::Input};
use kestrel_client::{
    online::{Account, LocalStream, Player, login_local},
    transport::Step,
};
use rsa::{PrivateKey, pkcs8::EncodePublicKey};
use std::{
    io::{self, Read},
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Deny,
    WrongPeer,
    RefuseJoin,
    WrongIdentity,
    Stall,
    PlayFailure,
    Accept(u8),
    Capture,
    Host,
    Staged,
    Reconnect(Reconnect),
}

#[derive(Clone, Copy, PartialEq)]
enum Reconnect {
    First,
    Second,
    SameProfile,
    Truncated,
}

struct Service {
    key: Arc<PrivateKey>,
    mode: Mode,
    writes: Arc<Mutex<Vec<u8>>>,
    joins: usize,
    hash: String,
    opens: usize,
    aborts: usize,
}
pub(super) struct Channel {
    tail: usize,
    gate: Option<Gate>,
    key: Arc<PrivateKey>,
    mode: Mode,
    writes: Arc<Mutex<Vec<u8>>>,
    reads: io::Cursor<Vec<u8>>,
    play_capture: Option<Box<cfb8::Decryptor<Aes128>>>,
    flushes: usize,
    play: bool,
}
enum Gate {
    Disconnect(Arc<AtomicBool>),
    Staged {
        transcript: fn() -> Vec<Vec<u8>>,
        phase: Arc<AtomicUsize>,
        ends: Vec<usize>,
    },
}

const NAME: &str = "Test_123";
const SETTINGS: &[u8] = b"\x15\x05en_US\x06\x02\x00\x00";
const SUCCESS: &[u8] = b"\x02\x2400112233-4455-4677-8899-aabbccddeeff\x08Test_123";
const UUID: [u8; 16] = 0x00112233_4455_4677_8899_aabbccddeeff_u128.to_be_bytes();

const SECOND_NAME: &str = "Test_456";
const SECOND_SUCCESS: &[u8] = b"\x02\x2411223344-5566-4788-99aa-bbccddeeff01\x08Test_456";
const SECOND_UUID: [u8; 16] = 0x11223344_5566_4788_99aa_bbccddeeff01_u128.to_be_bytes();

impl Mode {
    fn profile(self) -> ([u8; 16], &'static str, &'static [u8]) {
        if self == Self::Reconnect(Reconnect::Second) {
            (SECOND_UUID, SECOND_NAME, SECOND_SUCCESS)
        } else {
            (UUID, NAME, SUCCESS)
        }
    }
}

type ReconnectFixture<A> = (A, Arc<AtomicBool>, Arc<Mutex<Vec<u8>>>);
type StagedFixture<A> = (A, Arc<AtomicUsize>, Arc<Mutex<Vec<u8>>>);

pub(super) fn burst_fixture() -> StagedFixture<impl Account<Channel = Channel> + Send + 'static> {
    staged_fixture(viewport::burst_transcript)
}

pub(super) fn walk_fixture() -> StagedFixture<impl Account<Channel = Channel> + Send + 'static> {
    staged_fixture(viewport::walk_transcript)
}

fn staged_fixture(
    transcript: fn() -> Vec<Vec<u8>>,
) -> StagedFixture<impl Account<Channel = Channel> + Send + 'static> {
    let phase = Arc::new(AtomicUsize::new(0));
    let service = fixture_service(Mode::Staged);
    let writes = Arc::clone(&service.writes);
    let account = account::wrap_with_gate(
        service,
        Some(Gate::Staged {
            transcript,
            phase: Arc::clone(&phase),
            ends: Vec::new(),
        }),
    );
    (account, phase, writes)
}

pub(super) fn reconnect_fixture(
    second: bool,
) -> ReconnectFixture<impl Account<Channel = Channel> + Send + 'static> {
    let kind = if second {
        Reconnect::Second
    } else {
        Reconnect::First
    };
    fixture(kind)
}

pub(super) fn same_profile_fixture()
-> ReconnectFixture<impl Account<Channel = Channel> + Send + 'static> {
    fixture(Reconnect::SameProfile)
}

fn fixture(kind: Reconnect) -> ReconnectFixture<impl Account<Channel = Channel> + Send + 'static> {
    let disconnect = Arc::new(AtomicBool::new(false));
    let service = fixture_service(Mode::Reconnect(kind));
    let writes = Arc::clone(&service.writes);
    let account = account::wrap_with_gate(service, Some(Gate::Disconnect(Arc::clone(&disconnect))));
    (account, disconnect, writes)
}

fn fixture_service(mode: Mode) -> Service {
    Service {
        key: Arc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap()),
        mode,
        writes: Default::default(),
        joins: 0,
        hash: String::new(),
        opens: 0,
        aborts: 0,
    }
}

impl Account for Service {
    type Channel = Channel;
    fn abort_login(&mut self) {
        self.aborts += 1;
    }
    fn authorize(&mut self, _: Instant) -> Result<Player, Error> {
        if self.mode == Mode::Deny {
            return Err(Error::Authorization);
        }
        let (uuid, name, _) = self.mode.profile();
        Ok(Player {
            uuid,
            name: name.into(),
        })
    }
    fn open(&mut self, address: SocketAddr, _: Instant) -> Result<Channel, Error> {
        assert_eq!(address.to_string(), "127.0.0.1:25565");
        self.opens += 1;
        Ok(Channel {
            tail: 0,
            gate: None,
            key: self.key.clone(),
            mode: self.mode,
            writes: self.writes.clone(),
            reads: io::Cursor::default(),
            play_capture: None,
            flushes: 0,
            play: false,
        })
    }
    fn join(&mut self, player: &Player, hash: &str, _: Instant) -> Result<(), Error> {
        self.joins += 1;
        let (uuid, name, _) = self.mode.profile();
        assert_eq!((player.uuid, player.name.as_str()), (uuid, name));
        assert!(self.writes.lock().unwrap().is_empty());
        assert!(!hash.is_empty() && hash.len() <= 41);
        self.hash = hash.to_owned();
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
        if self.mode == Mode::PlayFailure {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.play = true;
        Ok(())
    }
}
impl Read for Channel {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.mode == Mode::Stall && self.flushes == 2 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut limit = b.len().min(if self.play { 13 } else { 3 });
        if let Some(Gate::Staged { phase, ends, .. }) = &self.gate
            && self.flushes >= 2
        {
            let index = phase.load(Ordering::Acquire).min(ends.len() - 1);
            let available = ends[index].saturating_sub(self.reads.position() as usize);
            if available == 0 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            return self.reads.read(&mut b[..limit.min(available)]);
        }
        let gate_closed = match &self.gate {
            Some(Gate::Disconnect(flag)) => !flag.load(Ordering::Acquire),
            // Two login flushes, settings, correction acknowledgement,
            // keepalive and finally the first movement.
            _ => self.flushes < 6,
        };
        if self.tail > 0 && gate_closed {
            let available = self.tail.saturating_sub(self.reads.position() as usize);
            if available == 0 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            limit = limit.min(available);
        }
        if self.mode == Mode::Host
            && self.play
            && self.reads.position() as usize == self.reads.get_ref().len()
        {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.reads.read(&mut b[..limit])
    }
}
impl Write for Channel {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = b.len().min(7);
        let mut writes = self.writes.lock().unwrap();
        let start = writes.len();
        writes.extend_from_slice(&b[..n]);
        if let Some(receive) = &mut self.play_capture {
            receive.decrypt(&mut writes[start..]);
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        let mut bytes = self.writes.lock().unwrap();
        self.flushes += 1;
        match self.flushes {
            1 => {
                assert_eq!(
                    *bytes,
                    kestrel_protocol::login::LoginStart::new(self.mode.profile().1)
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
                let (_, _, success) = self.mode.profile();
                let mut payload = match self.mode {
                    Mode::Capture | Mode::Host => viewport::transcript(self.mode == Mode::Capture),
                    Mode::Staged => {
                        let Some(Gate::Staged {
                            transcript, ends, ..
                        }) = &mut self.gate
                        else {
                            panic!("staged transcript requires a release gate");
                        };
                        // Keep the RSA response and capture the authored peer's decoded play.
                        self.play_capture =
                            Some(Box::new(cfb8::Decryptor::new((&key).into(), (&key).into())));
                        let segments = transcript();
                        assert!(!segments.is_empty());
                        let mut payload = Vec::with_capacity(segments.iter().map(Vec::len).sum());
                        for mut segment in segments {
                            assert!(!segment.is_empty());
                            payload.append(&mut segment);
                            ends.push(payload.len());
                        }
                        payload
                    }
                    Mode::Reconnect(kind) => {
                        let mut payload =
                            viewport::reconnect_transcript(kind == Reconnect::Second, success);
                        self.tail = payload
                            .strip_suffix(zipped(BYE).as_slice())
                            .expect("reconnect transcript must end with a compressed disconnect")
                            .len();
                        if kind == Reconnect::SameProfile {
                            payload.truncate(self.tail);
                        } else if kind == Reconnect::Truncated {
                            // Deliver the length prefix, then lose the peer.
                            payload.truncate(self.tail + 1);
                        }
                        payload
                    }
                    _ => {
                        let mut success = success.to_vec();
                        if self.mode == Mode::WrongIdentity {
                            *success.last_mut().unwrap() = b'4';
                        }
                        // Ground under the player's footprint, straddling two Z cells.
                        let mut terrain = bulk();
                        for z in [3, 4] {
                            terrain[23 + 12288 + 256 + 2 * (7 + 16 * z + 256 * 2)] = 16;
                        }
                        let threshold = if let Mode::Accept(n) = self.mode {
                            n
                        } else {
                            0
                        };
                        let encode = |body: &[u8]| {
                            if body.len() >= usize::from(threshold) {
                                zipped(body)
                            } else {
                                frame(&[&[0][..], body].concat())
                            }
                        };
                        let mut payload = [
                            frame(&[3, threshold]),
                            encode(&success),
                            encode(JOIN),
                            encode(&correction([-8.5, 3., 20.], 180., 0)),
                            encode(&terrain),
                            encode(&animal(9, 91, 12)),
                            encode(&[0x15, 9, 0, 0, 96, 1]),
                            encode(&[0x15, 9, 0, 0, 64, 1]),
                            encode(&[0x1c, 9, 0, 32, 127]),
                            encode(&[0x13, 1, 9]),
                            encode(&[0, 42]),
                        ]
                        .concat();
                        self.tail = payload.len();
                        // Hold a relative correction until after receiving the first
                        // encrypted movement. The stream cipher continues across it.
                        payload.extend(encode(&correction([-8.5, 3., 0.25], 180., 4)));
                        payload.extend(encode(BYE));
                        payload
                    }
                };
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
fn gpu_encrypted_pack_decline_preserves_scene_and_subsequent_updates() {
    const HASH: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
    let (mut account, phase, writes) = staged_fixture(|| {
        let url = b"https://packs.invalid/fixture.zip";
        let offer = [&[0x48][..], &frame(url), &frame(HASH)].concat();
        let clear = [&[0x23][..], &packed(POS), &[0]].concat();
        vec![
            [
                frame(&[3, 0]),
                zipped(SUCCESS),
                zipped(JOIN),
                zipped(&correction([-8.5, 3., 20.], 180., 0)),
                zipped(&bulk()),
            ]
            .concat(),
            zipped(&offer),
            [zipped(&clear), zipped(&[0, 42])].concat(),
            zipped(BYE),
        ]
    });
    let pack = kestrel_client::terrain::Terrain::load(None, &[]).unwrap();
    let mut h = Harness::with_palette(true, *pack.palette());
    let empty = h.center();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut pump = login_local(&mut h.scene, &mut account, deadline).unwrap();
    let play_start = writes.lock().unwrap().len();
    let now = Instant::now();
    let mut advance = |index, h: &mut Harness| {
        phase.store(index, Ordering::Release);
        let mut events = Vec::new();
        for _ in 0..128 {
            match pump.poll(&mut h.scene, now).unwrap() {
                Step::Progress => continue,
                Step::Event(event) => {
                    events.push(event);
                    if event == Event::Disconnect {
                        return events;
                    }
                }
                Step::Pending => {
                    h.camera = pump
                        .session(&h.scene)
                        .unwrap()
                        .camera(1.5, 1., 128.)
                        .unwrap();
                    pump.present(&mut h.scene, h.gpu.queue(), 32, &pack)
                        .unwrap();
                    return events;
                }
                Step::Eof => panic!("premature end of transcript"),
            }
        }
        panic!("stage {index} did not drain")
    };
    assert!(matches!(
        advance(0, &mut h).as_slice(),
        [Event::Join(_), Event::Correction, Event::Terrain]
    ));
    let mut ack = correction([-8.5, 3., 20.], 180., 0);
    ack[0] = 6;
    assert_eq!(
        &writes.lock().unwrap()[play_start..],
        [zipped(SETTINGS), zipped(&ack)].concat()
    );
    let wall = h.center();
    assert_ne!(wall, empty);
    let framing = Framing::negotiated(&[0]).unwrap();
    let mut offset = writes.lock().unwrap().len();
    let mut one_reply = || {
        let bytes = writes.lock().unwrap();
        let mut input = &bytes[offset..];
        let reply = framing.read(&mut input).unwrap();
        assert!(input.is_empty());
        offset = bytes.len();
        reply
    };
    assert_eq!(advance(1, &mut h), [Event::PackDeclined]);
    assert_eq!(h.center(), wall);
    let decline = one_reply();
    assert_eq!(decline.id(), 0x19);
    assert_eq!(decline.payload(), [frame(HASH), vec![1]].concat());
    assert_eq!(advance(2, &mut h), [Event::Terrain, Event::KeepAlive(42)]);
    assert_eq!(h.center(), empty);
    let heartbeat = one_reply();
    assert_eq!((heartbeat.id(), heartbeat.number()), (0, Ok(42)));
    assert_eq!(advance(3, &mut h), [Event::Disconnect]);
    assert_eq!(writes.lock().unwrap().len(), offset);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_encrypted_login_to_render_with_auth_denials() {
    let base = tempfile::tempdir().unwrap();
    write_tile(base.path(), "blocks/stone", &[[255, 0, 0]]);
    let pack = kestrel_client::terrain::Terrain::load(Some(base.path()), &[]).unwrap();
    let mut h = Harness::with_palette(true, *pack.palette());
    let empty = h.center();
    let key = Arc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap());
    let mut previous_key = None;
    for mode in [
        Mode::Deny,
        Mode::WrongPeer,
        Mode::RefuseJoin,
        Mode::WrongIdentity,
        Mode::Stall,
        Mode::PlayFailure,
        Mode::Accept(0),
        Mode::Accept(64),
    ] {
        let mut svc = Service {
            key: key.clone(),
            mode,
            writes: Default::default(),
            joins: 0,
            hash: String::new(),
            opens: 0,
            aborts: 0,
        };
        let epoch = h.scene.epoch();
        assert!(matches!(
            login_local(&mut h.scene, &mut svc, Instant::now()),
            Err(Error::Timeout)
        ));
        assert_eq!(svc.opens, 0);
        assert_eq!(svc.aborts, 1);
        let login = login_local(
            &mut h.scene,
            &mut svc,
            Instant::now() + Duration::from_secs(10),
        );
        assert_eq!(svc.opens, usize::from(mode != Mode::Deny));
        assert_eq!(svc.aborts, 1 + usize::from(login.is_err()));
        assert_eq!(
            svc.joins,
            usize::from(!matches!(mode, Mode::Deny | Mode::WrongPeer))
        );
        let Mode::Accept(threshold) = mode else {
            assert!(h.scene.is_current(&epoch));
            if matches!(mode, Mode::PlayFailure | Mode::Stall) {
                let expected = if mode == Mode::Stall {
                    io::ErrorKind::TimedOut
                } else {
                    io::ErrorKind::ConnectionAborted
                };
                assert!(
                    matches!(login,Err(Error::Wire(kestrel_protocol::Error::Io(kind))) if kind==expected)
                );
            } else if mode == Mode::WrongIdentity {
                assert!(matches!(
                    login,
                    Err(Error::Wire(kestrel_protocol::Error::Packet))
                ));
            } else {
                assert!(matches!(login, Err(Error::Authorization)));
                assert!(svc.writes.lock().unwrap().is_empty());
            }
            continue;
        };
        let mut pump = login.unwrap();
        assert!(!h.scene.is_current(&epoch));
        let settings = if SETTINGS.len() >= usize::from(threshold) {
            zipped(SETTINGS)
        } else {
            frame(&[&[0][..], SETTINGS].concat())
        };
        let mut events = vec![];
        let mut terrain = None;
        let mut objects = Vec::new();
        let mut now = Instant::now();
        for _ in 0..512 {
            // Slow poll cycles used to starve the next correction after movement.
            if events.last() == Some(&Event::KeepAlive(42)) {
                now += Duration::from_millis(25);
            }
            if let Step::Event(event) = pump.poll(&mut h.scene, now).unwrap() {
                events.push(event);
                // The RSA response is the only write until Join is validated.
                // The first correction must wait for the entire settings frame.
                if matches!(event, Event::Join(_)) {
                    assert_eq!(svc.writes.lock().unwrap().len(), 263);
                }
                if event == Event::Correction && events.len() == 2 {
                    assert_eq!(svc.writes.lock().unwrap().len(), 263 + settings.len());
                }
                if event == Event::KeepAlive(42) {
                    pump.input(&h.scene, Input::Focus(true)).unwrap();
                    pump.input(&h.scene, Input::Key(Key::Forward, true))
                        .unwrap();
                    now += Duration::from_millis(50);
                }
                if event == Event::Correction && events.len() > 2 {
                    let pose = pump.session(&h.scene).unwrap().pose().unwrap();
                    assert_eq!(pose.feet, [-8.5, 3., 20.15]);
                    pump.input(&h.scene, Input::Focus(false)).unwrap();
                }
                if event == Event::Terrain {
                    let session = pump.session(&h.scene).unwrap();
                    assert_eq!(session.view().state(POS), Some(16));
                    h.camera = session.camera(1.5, 1., 128.).unwrap();
                    let progress = pump
                        .present(&mut h.scene, h.gpu.queue(), 32, &pack)
                        .unwrap();
                    assert_eq!(progress.pending, 0);
                    let pixel = h.center();
                    assert!(pixel[0] > 100 && pixel[1] == 0 && pixel[2] == 0);
                    terrain = Some(pixel);
                }
                if event == Event::Object {
                    let progress = pump
                        .present(&mut h.scene, h.gpu.queue(), 32, &pack)
                        .unwrap();
                    assert_eq!(progress.unsupported_objects, 0);
                    objects.push(h.center());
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
                Event::Object,
                Event::Object,
                Event::Object,
                Event::Object,
                Event::Object,
                Event::KeepAlive(42),
                Event::Correction,
                Event::Disconnect
            ]
        ));
        let wall = terrain.unwrap();
        assert_eq!(objects[0], wall);
        assert_ne!(objects[2], wall);
        assert_ne!(objects[2], empty);
        assert_eq!(objects[3..], [wall, wall]);
        assert_eq!(h.center(), empty);
        let mut bytes = svc.writes.lock().unwrap();
        let secret: [u8; 16] = key
            .pkcs1v15_decrypt(&bytes[5..133])
            .unwrap()
            .try_into()
            .unwrap();
        assert!(previous_key.replace(secret) != Some(secret));
        // Independent signed integer conversion using two limbs.
        use sha1::{Digest, Sha1};
        let der = key.to_public_key().to_public_key_der().unwrap();
        let digest = Sha1::new()
            .chain_update(secret)
            .chain_update(der.as_bytes())
            .finalize();
        let mut high = u32::from_be_bytes(digest[..4].try_into().unwrap());
        let mut low = u128::from_be_bytes(digest[4..].try_into().unwrap());
        let sign = if high >> 31 != 0 {
            low = low.wrapping_neg();
            high = (!high).wrapping_add(u32::from(low == 0));
            "-"
        } else {
            ""
        };
        let expected = if high == 0 {
            format!("{sign}{low:x}")
        } else {
            format!("{sign}{high:x}{low:032x}")
        };
        assert!(svc.hash == expected);
        let response = &mut bytes[263..];
        cfb8::Decryptor::<Aes128>::new((&secret).into(), (&secret).into()).decrypt(response);
        let mut input = response
            .strip_prefix(settings.as_slice())
            .expect("expected Client Settings first under the negotiated compression");
        let framing = Framing::negotiated(&[threshold]).unwrap();
        let first = framing.read(&mut input).unwrap();
        assert_eq!(first.id(), 6);
        assert_eq!(first.payload(), &correction([-8.5, 3., 20.], 180., 0)[1..]);
        let second = framing.read(&mut input).unwrap();
        assert_eq!((second.id(), second.number()), (0, Ok(42)));
        let walk = framing.read(&mut input).unwrap();
        assert_eq!(walk.id(), 4);
        let mut coords = correction([-8.5, 3., 19.9], 0., 0)[1..25].to_vec();
        coords.push(1);
        assert_eq!(walk.payload(), coords);
        let corrected = framing.read(&mut input).unwrap();
        assert_eq!(corrected.id(), 6);
        assert_eq!(
            corrected.payload(),
            &correction([-8.5, 3., 20.15], 180., 0)[1..]
        );
        assert!(input.is_empty());
    }
}
