//! Entire reference handoff with an in-memory callback, authority and peer.
use super::*;
use crate::{
    Error,
    account::{TOKEN, browser::fixture_launch},
    online::Account,
};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

type Calls = Arc<Mutex<Vec<&'static str>>>;
type Host = ReferenceProvider<Authority, Script>;

struct Authority {
    calls: Calls,
    grants: VecDeque<ReferenceReview>,
    response: &'static [u8],
    java_deadline: Option<Instant>,
    identity_expires: Instant,
    session: Option<Arc<()>>,
}

struct Script {
    calls: Calls,
    inspections: usize,
    fail_at: usize,
}

fn fixture(expiries: [Instant; 3]) -> (Host, Calls, Weak<()>) {
    let calls = Calls::default();
    let session = Arc::new(());
    let live = Arc::downgrade(&session);
    let service = Authority {
        calls: calls.clone(),
        grants: expiries.map(super::policy_tests::reviewed).into(),
        response: br#"{"token_type":"Bearer","access_token":"fixture","expires_in":3600,"scope":"XboxLive.signin"}"#,
        java_deadline: None,
        identity_expires: expiries[0],
        session: Some(session),
    };
    let platform = Script {
        calls: calls.clone(),
        inspections: 0,
        fail_at: 0,
    };
    (
        ReferenceProvider {
            service,
            platform,
            binding: None,
        },
        calls,
        live,
    )
}

impl Platform for Script {
    type Channel = Peer;
    fn receive(
        &mut self,
        request: BrowserRequest<'_>,
        launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let state = request
            .url()
            .split('&')
            .find_map(|p| p.strip_prefix("state="))
            .unwrap();
        let input = format!(
            "GET /kestrel/callback?code=fixture&state={state} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            request.port()
        );
        fixture_launch(request, input.as_bytes(), launch)
    }
    fn inspect(&mut self, _: &Limit) -> Result<(), Failure> {
        self.calls.lock().unwrap().push("inspect");
        self.inspections += 1;
        if self.inspections == self.fail_at {
            Err(Failure::Denied)
        } else {
            Ok(())
        }
    }
    fn connect(&mut self, _: &Limit) -> Result<Peer, Failure> {
        self.calls.lock().unwrap().push("dial");
        Ok(Peer(LOCAL))
    }
}

impl ReferenceService for Authority {
    type Session = Arc<()>;
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.calls.lock().unwrap().push("lookup");
        Ok(DiscoveryApproval {
            client_id: [1; 16],
            redirect_port: 49612,
            expires: limit.deadline(),
            service_approved: true,
            account_consent: true,
        })
    }
    fn review_reference(&mut self, _: &Limit) -> Result<ReferenceReview, Failure> {
        self.calls.lock().unwrap().push("review");
        self.grants.pop_front().ok_or(Failure::Denied)
    }
    fn launch_browser(&mut self, url: &str, _: &Limit) -> Result<(), Failure> {
        assert!(
            url.starts_with("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?")
        );
        self.calls.lock().unwrap().push("browser");
        Ok(())
    }
    fn exchange_code(
        &mut self,
        endpoint: &str,
        form: &str,
        _: &Limit,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        assert_eq!(endpoint, TOKEN);
        assert!(form.contains("&code=fixture&code_verifier="));
        self.calls.lock().unwrap().push("redeem");
        Ok(Zeroizing::new(self.response.to_vec()))
    }
    fn verify_java(&mut self, access: &str, limit: &Limit) -> Result<Identity<Arc<()>>, Failure> {
        self.java_deadline = Some(limit.deadline());
        assert_eq!(access, "fixture");
        Ok(Identity {
            session: self.session.take().unwrap(),
            profile: Player {
                uuid: [2; 16],
                name: "Fixture".into(),
            },
            expires: self.identity_expires,
            owns_java: true,
            multiplayer: true,
        })
    }
    fn join(
        &mut self,
        session: Arc<()>,
        player: &Player,
        hash: &str,
        _: &Limit,
    ) -> Result<(), Failure> {
        assert_eq!(Arc::strong_count(&session), 1);
        assert_eq!(player.uuid, [2; 16]);
        assert_eq!(player.name, "Fixture");
        assert_eq!(hash, "-ae12");
        self.calls.lock().unwrap().push("join");
        Ok(())
    }
}

const KNOWN: [&str; 9] = [
    "review", "browser", "redeem", "inspect", "review", "dial", "inspect", "review", "join",
];

#[test]
fn microsoft_lifetime_bounds_java_verification_and_later_approvals() {
    let lifetime = Duration::from_secs(3600);
    let until = Instant::now() + lifetime * 2;
    let (provider, calls, _) = fixture([until; 3]);
    let mut account = LocalAccount::new(provider);
    let before = Instant::now();
    let player = account.authorize(until).unwrap();
    let deadline = account.provider.service.java_deadline.unwrap();
    assert!((before + lifetime..=Instant::now() + lifetime).contains(&deadline));
    assert_eq!(account.login_expiry(), Some(deadline));
    let _stream = account.open(LOCAL, until).unwrap();
    account.join(&player, "-ae12", until).unwrap();
    assert_eq!(account.login_expiry(), Some(deadline));
    assert_eq!(*calls.lock().unwrap(), KNOWN);
}

#[test]
fn ambiguous_exchange_stops_before_java_verification_and_cannot_retry() {
    let until = Instant::now() + Duration::from_secs(60);
    let (mut provider, calls, _) = fixture([until; 3]);
    provider.service.response = br#"{"access_token":"fixture","token_type":"Bearer",
        "scope":"XboxLive.signin","expires_in":60,"expires_in":3600}"#;
    let mut account = LocalAccount::new(provider);
    assert_eq!(account.authorize(until).err(), Some(Error::Authorization));
    assert_eq!(account.login_expiry(), None);
    assert!(account.open(LOCAL, until).is_err());
    assert!(account.authorize(until).is_err());
    assert_eq!(account.provider.service.java_deadline, None);
    assert_eq!(*calls.lock().unwrap(), ["review", "browser", "redeem"]);
}

#[test]
fn known_player_rechecked_at_each_boundary_and_session_spent() {
    let now = Instant::now();
    let until = |s| now + Duration::from_secs(s);
    let host = until(300);
    let initial = until(180);
    for [open, join] in [[until(120), until(60)], [until(120), host], [host, host]] {
        let (provider, calls, live) = fixture([initial, open, join]);
        let mut account = LocalAccount::new(provider);
        let player = account.authorize(host).unwrap();
        assert_eq!(account.login_expiry(), Some(initial));
        let _stream = account.open(LOCAL, host).unwrap();
        assert_eq!(account.login_expiry(), Some(initial.min(open)));
        assert!(live.upgrade().is_some());
        account.join(&player, "-ae12", host).unwrap();
        assert!(live.upgrade().is_none());
        assert_eq!(account.login_expiry(), Some(initial.min(open).min(join)));
        assert_eq!(
            account.join(&player, "-ae12", host),
            Err(Error::Authorization)
        );
        assert!(account.open(LOCAL, host).is_err());
        assert!(account.authorize(host).is_err());
        assert_eq!(*calls.lock().unwrap(), KNOWN);
    }
}

#[test]
fn denied_initial_review_never_binds_or_opens_a_browser() {
    let until = Instant::now() + Duration::from_secs(60);
    let (mut provider, calls, _) = fixture([until; 3]);
    provider.service.grants[0].owner_started = false;
    let mut account = LocalAccount::new(provider);
    assert_eq!(account.authorize(until).err(), Some(Error::Authorization));
    assert_eq!(*calls.lock().unwrap(), ["review"]);
}

#[test]
fn changed_files_or_authority_retire_the_session_before_the_next_operation() {
    let until = Instant::now() + Duration::from_secs(60);
    for stage in [1, 2] {
        for fault in ["files", "instance", "account", "listener", "expiry"] {
            let (mut provider, calls, live) = fixture([until; 3]);
            let grant = &mut provider.service.grants[stage];
            match fault {
                "files" => provider.platform.fail_at = stage,
                "instance" => grant.instance[0] ^= 1,
                "account" => grant.launch.selected_profile[0] ^= 1,
                "listener" => grant.listener_verified = false,
                "expiry" => grant.launch.expires = Instant::now(),
                _ => unreachable!(),
            }
            let mut account = LocalAccount::new(provider);
            let player = account.authorize(until).unwrap();
            let result = if stage == 1 {
                account.open(LOCAL, until).map(drop)
            } else {
                let _stream = account.open(LOCAL, until).unwrap();
                account.join(&player, "-ae12", until)
            };
            let expected = if fault == "expiry" {
                Error::Timeout
            } else {
                Error::Authorization
            };
            assert_eq!(result, Err(expected));
            assert_eq!(account.login_expiry(), None);
            assert!(live.upgrade().is_none());
            assert!(account.open(LOCAL, until).is_err());
            let count = if stage == 1 { 5 } else { 8 };
            assert_eq!(
                *calls.lock().unwrap(),
                &KNOWN[..count - usize::from(fault == "files")]
            );
        }
    }
}

#[test]
fn discovery_and_confirmation_have_separate_reviews() {
    let until = Instant::now() + Duration::from_secs(30);
    let (provider, calls, live) = fixture([until; 3]);
    let mut selection = supervisor::Selection::start(provider, until).unwrap();
    let selected = loop {
        if let Some(p) = selection.poll().unwrap() {
            break Player {
                uuid: p.uuid,
                name: p.name.clone(),
            };
        }
        std::thread::yield_now();
    };
    assert_eq!(*calls.lock().unwrap(), ["lookup", "browser", "redeem"]);
    let launch = crate::host::Launch {
        account: (),
        terrain: crate::terrain::Terrain::load(None, &[]).unwrap(),
        resources: None,
        trial: None,
        deadline: until,
        options: crate::viewport::Options {
            eye_height: 1.5,
            fov_y: 1.,
            far: 128.,
            sections: 8,
            upload: Default::default(),
            observe: None,
        },
    };
    let (owner, launch) = selection.confirm(&selected, launch).unwrap().into_parts();
    let mut account = launch.account;
    let player = account.authorize(until).unwrap();
    let _channel = account.open(LOCAL, until).unwrap();
    account.join(&player, "-ae12", until).unwrap();
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "lookup", "browser", "redeem", "review", "inspect", "review", "dial", "inspect",
            "review", "join"
        ]
    );
    assert!(live.upgrade().is_none());
    drop(owner);
}

struct Peer(SocketAddr);

impl LocalStream for Peer {
    fn peer(&self) -> io::Result<SocketAddr> {
        Ok(self.0)
    }
    fn set_limit(&mut self, _: Duration) -> io::Result<()> {
        unreachable!()
    }
    fn start_play(&mut self) -> io::Result<()> {
        unreachable!()
    }
}

impl Read for Peer {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        unreachable!()
    }
}

impl Write for Peer {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        unreachable!()
    }
    fn flush(&mut self) -> io::Result<()> {
        unreachable!()
    }
}
