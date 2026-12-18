//! Synthetic browser and token exchange for the encrypted host transcript.
use super::{Account, Channel, Gate, Player, Service, SocketAddr};
use kestrel_client::account::{
    Approval, Discovery, DiscoveryApproval, DiscoveryProvider, Failure, Identity, Limit,
    LocalAccount, Provider,
};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use zeroize::Zeroizing;

const CLIENT_ID: [u8; 16] = 0x11223344_5566_4788_99aa_bbccddeeff00_u128.to_be_bytes();
const REDIRECT_PORT: u16 = 49612;
const CONFIRMED_PLAY: [&str; 8] = [
    "review_discovery",
    "browser",
    "redeem",
    "review",
    "revalidate",
    "open",
    "revalidate",
    "join",
];

pub(super) fn wrap(service: Service) -> impl Account<Channel = Channel> {
    wrap_with_gate(service, None)
}

pub(super) fn wrap_with_gate(
    service: Service,
    gate: Option<Gate>,
) -> impl Account<Channel = Channel> {
    LocalAccount::new(Fixture {
        gate,
        ..Fixture::new(service)
    })
}

struct Fixture {
    service: Service,
    grants: Option<Grants>,
    revoke_on_join_review: Option<(Discovery, Result<(), Failure>)>,
    gate: Option<Gate>,
    challenge: Option<String>,
    challenge_prefix: usize,
    calls: Arc<Mutex<Vec<&'static str>>>,
}

#[derive(Clone, Copy)]
struct Grants {
    launch: super::Instant,
    open: super::Instant,
    join: super::Instant,
}

impl Fixture {
    fn new(service: Service) -> Self {
        Self {
            service,
            grants: None,
            revoke_on_join_review: None,
            gate: None,
            challenge: None,
            challenge_prefix: 0,
            calls: Default::default(),
        }
    }

    fn with_shorter_grants() -> (Self, Grants) {
        use super::{Duration, Instant, Mode, fixture_service};
        let mut provider = Self::new(fixture_service(Mode::Capture));
        let now = Instant::now();
        let grants = Grants {
            launch: now + Duration::from_secs(30),
            open: now + Duration::from_secs(20),
            join: now + Duration::from_secs(15),
        };
        provider.grants = Some(grants);
        (provider, grants)
    }

    fn record(&self, operation: &'static str) {
        self.calls.lock().unwrap().push(operation);
    }
}

fn check_parameter(value: &str) {
    assert_eq!(value.len(), 43);
    assert!(
        value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    );
}

#[test]
fn one_approval_cannot_change_server_profile_or_challenge_or_be_reused() {
    use super::{Duration, Error, Instant, Mode, PrivateKey};
    let key = Arc::new(PrivateKey::new(&mut getrandom::SysRng, 1024).unwrap());
    let fresh = |mode| {
        LocalAccount::new(Fixture::new(Service {
            key: key.clone(),
            mode,
            writes: Default::default(),
            joins: 0,
            hash: String::new(),
            opens: 0,
            aborts: 0,
        }))
    };
    let endpoint = "127.0.0.1:25565".parse().unwrap();
    let until = Instant::now() + Duration::from_secs(15);
    let mut local = fresh(Mode::Host);
    local.authorize(until).unwrap();
    assert!(
        local
            .open("127.0.0.1:25566".parse().unwrap(), until)
            .is_err()
    );
    assert!(local.open(endpoint, until).is_err());
    let mut wrong_peer = fresh(Mode::WrongPeer);
    wrong_peer.authorize(until).unwrap();
    assert!(wrong_peer.open(endpoint, until).is_err());

    for case in ["identity", "name", "invalid", "expired", "denied", "valid"] {
        let mut local = fresh(if case == "denied" {
            Mode::RefuseJoin
        } else {
            Mode::Host
        });
        let mut player = local.authorize(until).unwrap();
        let _channel = local.open(endpoint, until).unwrap();
        let mut hash = "-ae12";
        let mut deadline = until;
        match case {
            "identity" => player.uuid[0] ^= 1,
            "name" => player.name.make_ascii_lowercase(),
            "invalid" => hash = "+ae12",
            "expired" => deadline = Instant::now(),
            _ => {}
        }
        let result = local.join(&player, hash, deadline);
        assert_eq!(
            result,
            match case {
                "valid" => Ok(()),
                "expired" => Err(Error::Timeout),
                _ => Err(Error::Authorization),
            }
        );
        assert_eq!(
            local.join(&player, "-ae12", until),
            Err(Error::Authorization)
        );
        assert!(local.authorize(until).is_err());
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_interrupted_challenge_retires_borrowed_account() {
    use super::{Duration, Error, Harness, Instant, Mode, fixture_service, io, login_local};

    let mut h = Harness::new(true);
    let epoch = h.scene.epoch();
    let service = fixture_service(Mode::Host);
    let writes = service.writes.clone();
    let mut account = LocalAccount::new(Fixture {
        // Stop in the middle of the challenge's two-byte length.
        challenge_prefix: 1,
        ..Fixture::new(service)
    });
    let until = Instant::now() + Duration::from_secs(15);
    assert!(matches!(
        login_local(&mut h.scene, &mut account, until),
        Err(Error::Wire(kestrel_protocol::Error::Io(
            io::ErrorKind::WouldBlock
        )))
    ));
    assert!(h.scene.is_current(&epoch));
    assert!(writes.lock().unwrap().is_empty());
    assert!(account.login_expiry().is_none());
    let (uuid, name, _) = Mode::Host.profile();
    let player = Player {
        uuid,
        name: name.into(),
    };
    assert_eq!(
        account.join(&player, "-ae12", until),
        Err(Error::Authorization)
    );
    assert!(account.authorize(until).is_err());
}

#[test]
fn reconnect_authorizes_two_distinct_profiles() {
    use super::{Duration, Instant, reconnect_fixture, same_profile_fixture};

    let deadline = Instant::now() + Duration::from_secs(15);
    let (mut first, _, _) = reconnect_fixture(false);
    let (mut second, _, _) = reconnect_fixture(true);
    let (mut same, _, _) = same_profile_fixture();
    let first = first.authorize(deadline).unwrap();
    let second = second.authorize(deadline).unwrap();
    let same = same.authorize(deadline).unwrap();
    assert_ne!(first.uuid, second.uuid);
    assert_ne!(first.name, second.name);
    assert_eq!(first.uuid, same.uuid);
    assert_eq!(first.name, same.name);
}

#[test]
fn selection_revoked_during_join_review_overrides_approval_and_denial() {
    use super::Error;

    let endpoint = "127.0.0.1:25565".parse().unwrap();
    for result in [Ok(()), Err(Failure::Denied)] {
        let (mut provider, grants) = Fixture::with_shorter_grants();
        let calls = Arc::clone(&provider.calls);
        let mut owner = Discovery::default();
        let attempt = owner.begin();
        // Drop the owner inside the second review, without racing a worker.
        provider.revoke_on_join_review = Some((owner, result));
        let deadline = grants.launch;
        let pending = attempt.discover(provider, deadline).unwrap();
        let selected = Player {
            uuid: pending.profile().uuid,
            name: pending.profile().name.clone(),
        };
        let mut account = pending.confirm(&selected).unwrap();
        let token = account.selection_cancellation();
        let player = account.authorize(deadline).unwrap();
        let _channel = account.open(endpoint, deadline).unwrap();
        assert_eq!(account.login_expiry(), Some(grants.open));
        assert!(!token.cancelled());

        assert_eq!(account.join(&player, "-ae12", deadline), Err(Error::Closed));
        assert!(token.cancelled());
        assert!(account.login_expiry().is_none());
        assert_eq!(
            account.join(&player, "-ae12", deadline),
            Err(Error::Authorization)
        );
        assert!(matches!(
            account.open(endpoint, deadline),
            Err(Error::Authorization)
        ));
        assert!(matches!(
            account.authorize(deadline),
            Err(Error::Authorization)
        ));
        assert_eq!(*calls.lock().unwrap(), CONFIRMED_PLAY[..7]);
    }
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_discovered_profile_requires_confirmation_before_encrypted_play() {
    use super::{Harness, Instant, login_local};

    let mut h = Harness::new(true);
    let old_epoch = h.scene.epoch();
    let (provider, grants) = Fixture::with_shorter_grants();
    let calls = Arc::clone(&provider.calls);
    let mut discovery = Discovery::default();
    let deadline = grants.launch;
    let pending = discovery.begin().discover(provider, deadline).unwrap();
    let selected = Player {
        uuid: pending.profile().uuid,
        name: pending.profile().name.clone(),
    };
    assert_eq!(selected.uuid, super::UUID);
    assert_eq!(selected.name, super::NAME);
    let discovery_only = ["review_discovery", "browser", "redeem"];
    assert_eq!(*calls.lock().unwrap(), discovery_only);
    let mut account = pending.confirm(&selected).unwrap();
    assert_eq!(*calls.lock().unwrap(), discovery_only);
    assert!(h.scene.is_current(&old_epoch));

    let mut pump = login_local(&mut h.scene, &mut account, deadline).unwrap();
    // Join spent the session, but the host still needs the final grant for delivery.
    assert_eq!(account.login_expiry(), Some(grants.join));
    assert_eq!(*calls.lock().unwrap(), CONFIRMED_PLAY);
    assert!(!h.scene.is_current(&old_epoch));
    let now = Instant::now();
    check_capture_transcript(|| pump.poll(&mut h.scene, now).unwrap());
    assert!(account.authorize(deadline).is_err());
    assert_eq!(*calls.lock().unwrap(), CONFIRMED_PLAY);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_supervisor_selection_is_required_through_viewport_delivery() {
    use super::{Duration, Error, Instant, Offscreen, capture};
    use kestrel_client::{host, supervisor::Selection, terrain::Terrain, viewport::Options};
    use winit::window::WindowId;

    enum Revoke {
        BeforeLaunch,
        BeforeDelivery,
        AfterDisconnect,
    }
    let gpu = Offscreen::new().unwrap();
    for revoke in [
        Revoke::BeforeLaunch,
        Revoke::BeforeDelivery,
        Revoke::AfterDisconnect,
    ] {
        let (provider, grants) = Fixture::with_shorter_grants();
        let calls = Arc::clone(&provider.calls);
        let writes = Arc::clone(&provider.service.writes);
        let deadline = grants.launch;
        let mut selection = Selection::start(provider, deadline).unwrap();
        let selected = loop {
            if let Some(player) = selection.poll().unwrap() {
                break Player {
                    uuid: player.uuid,
                    name: player.name.clone(),
                };
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(selected.uuid, super::UUID);
        assert_eq!(selected.name, super::NAME);
        let plan = host::Launch {
            account: (),
            terrain: Terrain::load(None, &[]).unwrap(),
            resources: None,
            options: Options {
                eye_height: 1.5,
                fov_y: 1.,
                far: 128.,
                sections: 8,
                upload: Default::default(),
                observe: None,
            },
            deadline,
            trial: None,
        };
        let (owner, launch) = selection.confirm(&selected, plan).unwrap().into_parts();
        let token = launch.account.selection_cancellation();
        assert!(!token.cancelled());
        let discovery_only = ["review_discovery", "browser", "redeem"];
        assert_eq!(*calls.lock().unwrap(), discovery_only);
        let begin = || {
            host::begin(
                WindowId::dummy(),
                gpu.device(),
                capture::FORMAT,
                launch.terrain,
                launch.account,
                launch.deadline,
            )
        };
        if matches!(revoke, Revoke::BeforeLaunch) {
            drop(owner);
            assert!(token.cancelled());
            assert!(matches!(begin(), Err(host::Error::Client(Error::Closed))));
            assert_eq!(*calls.lock().unwrap(), discovery_only);
            continue;
        }
        let mut pending = begin().unwrap();
        if matches!(revoke, Revoke::BeforeDelivery) {
            // The scripted peer has received the complete encryption response.
            // Revoke after dispatch, before the host accepts the worker result.
            while writes.lock().unwrap().len() < 263 {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            drop(owner);
            assert!(token.cancelled());
            assert!(matches!(
                pending.take_ready(),
                Err(host::Error::Client(Error::Closed))
            ));
            // The worker may still be unwinding. Both its provider and the
            // encrypted channel must release the transcript without delivery.
            while Arc::strong_count(&writes) != 1 {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(calls.lock().unwrap().last(), Some(&"join"));
            continue;
        }
        let mut viewport = loop {
            if let Some(viewport) = pending.take_ready().unwrap() {
                break viewport;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(!token.cancelled());
        assert_eq!(*calls.lock().unwrap(), CONFIRMED_PLAY);
        let now = Instant::now();
        check_capture_transcript(|| viewport.poll(now).unwrap());
        drop(owner);
        assert!(token.cancelled());
    }
}

fn check_capture_transcript(mut poll: impl FnMut() -> super::Step) {
    use super::{Event, Step};

    let mut next = || {
        for _ in 0..4096 {
            match poll() {
                Step::Event(event) => return event,
                Step::Progress => continue,
                other => panic!("expected another encrypted play event, got {other:?}"),
            }
        }
        panic!("no complete event in the bounded transcript");
    };
    assert!(matches!(next(), Event::Join(_)));
    assert_eq!(next(), Event::Correction);
    for _ in 0..11 {
        assert_eq!(next(), Event::Terrain);
    }
    assert_eq!(next(), Event::Object);
    assert_eq!(next(), Event::Terrain);
    assert_eq!(next(), Event::Object);
    assert_eq!(next(), Event::Disconnect);
}

impl DiscoveryProvider for Fixture {
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.record("review_discovery");
        Ok(DiscoveryApproval {
            client_id: CLIENT_ID,
            redirect_port: REDIRECT_PORT,
            expires: limit.deadline(),
            service_approved: true,
            account_consent: true,
        })
    }
}

impl Provider for Fixture {
    type Channel = Channel;
    type Session = ();

    fn review(&mut self, limit: &Limit) -> Result<Approval, Failure> {
        self.record("review");
        Ok(Approval {
            client_id: CLIENT_ID,
            redirect_port: REDIRECT_PORT,
            selected_profile: self.service.mode.profile().0,
            expires: limit.deadline(),
            service_approved: true,
            account_consent: true,
            isolated_server: true,
        })
    }

    fn browser(
        &mut self,
        request: kestrel_client::account::BrowserRequest<'_>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let url = request.url();
        let port = request.port();
        let limit = request.limit();
        self.record("browser");
        assert_eq!(port, REDIRECT_PORT);
        let prefix = concat!(
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?",
            "client_id=11223344-5566-4788-99aa-bbccddeeff00&response_type=code&response_mode=query",
            "&redirect_uri=http%3A%2F%2F127.0.0.1%3A49612%2Fkestrel%2Fcallback",
            "&scope=XboxLive.signin&state=",
        );
        let (state, challenge) = url
            .strip_prefix(prefix)
            .unwrap()
            .strip_suffix("&code_challenge_method=S256&prompt=select_account")
            .unwrap()
            .split_once("&code_challenge=")
            .unwrap();
        check_parameter(state);
        check_parameter(challenge);
        assert!(self.challenge.replace(challenge.to_owned()).is_none());
        let request = format!(
            "GET /kestrel/callback?code=fixture%2b%3d&state={state} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        );
        kestrel_client::account::read_callback(&mut request.as_bytes(), limit)
    }

    fn redeem(
        &mut self,
        endpoint: &str,
        form: &str,
        limit: &Limit,
    ) -> Result<Identity<()>, Failure> {
        self.record("redeem");
        assert_eq!(
            endpoint,
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/token"
        );
        let verifier = form
            .strip_prefix(concat!(
                "client_id=11223344-5566-4788-99aa-bbccddeeff00&grant_type=authorization_code",
                "&redirect_uri=http%3A%2F%2F127.0.0.1%3A49612%2Fkestrel%2Fcallback",
                "&scope=XboxLive.signin&code=fixture%2B%3D&code_verifier=",
            ))
            .unwrap();
        check_parameter(verifier);
        // Check the challenge against the digest in six-bit groups, including the final padding bits.
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let digest = Sha256::digest(verifier.as_bytes());
        for (index, byte) in self.challenge.take().unwrap().bytes().enumerate() {
            let bits = (6 * index..6 * index + 6).fold(0usize, |value, bit| {
                let b = digest.get(bit / 8).copied().unwrap_or(0);
                value * 2 + usize::from((b >> (7 - bit % 8)) & 1)
            });
            assert_eq!(byte, alphabet[bits]);
        }
        Ok(Identity {
            session: (),
            profile: self
                .service
                .authorize(limit.deadline())
                .map_err(|_| Failure::Denied)?,
            expires: limit.deadline(),
            owns_java: true,
            multiplayer: true,
        })
    }

    fn revalidate(&mut self, limit: &Limit) -> Result<super::Instant, Failure> {
        self.record("revalidate");
        let Some(grants) = self.grants else {
            return Ok(limit.deadline());
        };
        if self.service.opens == 0 {
            assert_eq!(limit.deadline(), grants.launch);
            Ok(grants.open)
        } else {
            assert_eq!(limit.deadline(), grants.open);
            if let Some((owner, result)) = self.revoke_on_join_review.take() {
                drop(owner);
                result?;
            }
            Ok(grants.join)
        }
    }

    fn open(&mut self, endpoint: SocketAddr, limit: &Limit) -> Result<Channel, Failure> {
        self.record("open");
        if let Some(grants) = self.grants {
            assert_eq!(limit.deadline(), grants.open);
        }
        let mut channel = self
            .service
            .open(endpoint, limit.deadline())
            .map_err(|_| Failure::Denied)?;
        channel.gate = self.gate.take();
        // The fixture's gate blocks reads after this many bytes, or never at 0.
        channel.tail = self.challenge_prefix;
        Ok(channel)
    }

    fn join(&mut self, (): (), player: &Player, hash: &str, limit: &Limit) -> Result<(), Failure> {
        self.record("join");
        if let Some(grants) = self.grants {
            assert_eq!(limit.deadline(), grants.join);
        }
        assert_eq!(self.challenge_prefix, 0, "join after a partial challenge");
        self.service
            .join(player, hash, limit.deadline())
            .map_err(|_| Failure::Denied)
    }
}
