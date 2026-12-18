//! First-time selection ends at approval. No listener, browser or game socket.
use super::*;
use std::{
    net::TcpStream,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

const CLIENT: [u8; 16] = [0x11; 16];
const PORT: u16 = 49152;
const DISCOVERED: &[&str] = &["discover", "browser", "redeem"];
const REVIEWED: &[&str] = &["discover", "browser", "redeem", "launch"];

fn player() -> Player {
    Player {
        uuid: [0x22; 16],
        name: "Fixture_A".into(),
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

struct Probe {
    calls: Mutex<Vec<&'static str>>,
    session: Weak<()>,
}

impl Probe {
    fn record(&self, stage: &'static str) {
        self.calls.lock().unwrap().push(stage);
    }

    fn check(&self, calls: &[&str], live: bool) {
        assert_eq!(*self.calls.lock().unwrap(), calls);
        assert_eq!(self.session.strong_count(), usize::from(live));
    }
}

struct Fixture {
    probe: Arc<Probe>,
    discovery: Option<DiscoveryApproval>,
    launch: Option<Approval>,
    identity: Option<Identity<Arc<()>>>,
    unrelated_callback: bool,
}

fn fixture() -> (Fixture, Arc<Probe>) {
    let session = Arc::new(());
    let probe = Arc::new(Probe {
        calls: Mutex::new(Vec::new()),
        session: Arc::downgrade(&session),
    });
    let expires = deadline();
    let service = Fixture {
        probe: probe.clone(),
        discovery: Some(DiscoveryApproval {
            client_id: CLIENT,
            redirect_port: PORT,
            expires,
            service_approved: true,
            account_consent: true,
        }),
        launch: Some(Approval {
            client_id: CLIENT,
            redirect_port: PORT,
            expires,
            service_approved: true,
            account_consent: true,
            selected_profile: player().uuid,
            isolated_server: true,
        }),
        identity: Some(Identity {
            session,
            profile: player(),
            expires,
            owns_java: true,
            multiplayer: true,
        }),
        unrelated_callback: false,
    };
    (service, probe)
}

impl DiscoveryProvider for Fixture {
    fn review_discovery(&mut self, _: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.probe.record("discover");
        self.discovery.take().ok_or(Failure::Denied)
    }
}

impl Provider for Fixture {
    type Session = Arc<()>;
    type Channel = TcpStream;

    fn review(&mut self, _: &Limit) -> Result<Approval, Failure> {
        self.probe.record("launch");
        self.launch.take().ok_or(Failure::Denied)
    }

    fn browser(
        &mut self,
        request: crate::account::BrowserRequest<'_>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let url = request.url();
        let port = request.port();

        self.probe.record("browser");
        assert_eq!(port, PORT);
        let state = if self.unrelated_callback {
            "unrelated"
        } else {
            url.split('&')
                .find_map(|field| field.strip_prefix("state="))
                .expect("missing request state")
        };
        let input = Zeroizing::new(
            format!(
                "GET {}?state={state}&code=fixture HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
                callback::PATH
            )
            .into_bytes(),
        );
        browser::fixture_callback(request, &input)
    }

    fn redeem(&mut self, _: &str, _: &str, _: &Limit) -> Result<Identity<Self::Session>, Failure> {
        self.probe.record("redeem");
        self.identity.take().ok_or(Failure::Denied)
    }

    fn open(&mut self, _: SocketAddr, _: &Limit) -> Result<Self::Channel, Failure> {
        panic!("selection must never open a connection")
    }

    fn join(&mut self, _: Self::Session, _: &Player, _: &str, _: &Limit) -> Result<(), Failure> {
        panic!("selection must never join")
    }
}

#[test]
fn discovery_checks_deadline_and_approval_before_browser() {
    let mut owner = Discovery::default();
    let (service, probe) = fixture();
    assert_eq!(
        owner.begin().discover(service, Instant::now()).err(),
        Some(Failure::Timeout)
    );
    probe.check(&[], false);

    let invalid: [fn(&mut DiscoveryApproval); 6] = [
        |a| a.account_consent = false,
        |a| a.service_approved = false,
        |a| a.client_id = [0; 16],
        |a| a.redirect_port = LOCAL.port(),
        |a| a.redirect_port = 1023,
        |a| a.expires = Instant::now(),
    ];
    for invalidate in invalid {
        let (mut service, probe) = fixture();
        invalidate(service.discovery.as_mut().unwrap());
        assert!(owner.begin().discover(service, deadline()).is_err());
        probe.check(&["discover"], false);
    }
    let (mut service, probe) = fixture();
    service.discovery = None;
    assert_eq!(
        owner.begin().discover(service, deadline()).err(),
        Some(Failure::Denied)
    );
    probe.check(&["discover"], false);
}

#[test]
fn discovery_rejects_wrong_callback_and_ineligible_identities() {
    let mut owner = Discovery::default();
    let (mut service, probe) = fixture();
    service.unrelated_callback = true;
    assert!(owner.begin().discover(service, deadline()).is_err());
    probe.check(&["discover", "browser"], false);

    let invalid: [fn(&mut Identity<Arc<()>>); 5] = [
        |i| i.profile.uuid = [0; 16],
        |i| i.profile.name = "bad name".into(),
        |i| i.owns_java = false,
        |i| i.multiplayer = false,
        |i| i.expires = Instant::now(),
    ];
    for invalidate in invalid {
        let (mut service, probe) = fixture();
        invalidate(service.identity.as_mut().unwrap());
        assert!(owner.begin().discover(service, deadline()).is_err());
        probe.check(DISCOVERED, false);
    }
}

#[test]
fn dismissing_or_changing_the_presented_identity_releases_the_session() {
    let mut owner = Discovery::default();
    for choice in ["dismiss", "name", "uuid"] {
        let (service, probe) = fixture();
        let pending = owner.begin().discover(service, deadline()).unwrap();
        assert_eq!(pending.profile().uuid, player().uuid);
        assert_eq!(pending.profile().name, player().name);
        probe.check(DISCOVERED, true);
        if choice == "dismiss" {
            drop(pending);
        } else {
            let mut selected = player();
            if choice == "name" {
                selected.name.make_ascii_lowercase();
            } else {
                selected.uuid[0] ^= 1;
            }
            assert_eq!(pending.confirm(&selected).err(), Some(Failure::Denied));
        }
        probe.check(DISCOVERED, false);
    }
}

#[test]
fn pending_selection_cannot_outlive_the_redeemed_session() {
    let mut owner = Discovery::default();
    let (mut service, probe) = fixture();
    let expiry = Instant::now() + Duration::from_millis(250);
    service.identity.as_mut().unwrap().expires = expiry;
    let pending = owner.begin().discover(service, deadline()).unwrap();
    probe.check(DISCOVERED, true);
    std::thread::sleep(expiry.saturating_duration_since(Instant::now()));
    assert_eq!(pending.confirm(&player()).err(), Some(Failure::Timeout));
    probe.check(DISCOVERED, false);
}

#[test]
fn confirmation_alone_never_authorizes_a_connection() {
    let mut owner = Discovery::default();
    let (service, probe) = fixture();
    let pending = owner.begin().discover(service, deadline()).unwrap();
    let mut account = pending.confirm(&player()).unwrap();
    assert_eq!(
        account.open(LOCAL, deadline()).err(),
        Some(Error::Authorization)
    );
    probe.check(DISCOVERED, false);
    assert!(account.authorize(deadline()).is_err());
    probe.check(DISCOVERED, false);
}

#[test]
fn confirmation_requires_separate_matching_launch_approval() {
    let mut owner = Discovery::default();
    let invalid: [fn(&mut Approval); 7] = [
        |a| a.client_id[0] ^= 1,
        |a| a.redirect_port += 1,
        |a| a.selected_profile[0] ^= 1,
        |a| a.service_approved = false,
        |a| a.account_consent = false,
        |a| a.isolated_server = false,
        |a| a.expires = Instant::now(),
    ];
    for change in invalid.into_iter().map(Some).chain([None]) {
        let (mut service, probe) = fixture();
        if let Some(change) = change {
            change(service.launch.as_mut().unwrap());
        } else {
            service.launch = None;
        }
        let pending = owner.begin().discover(service, deadline()).unwrap();
        let mut account = pending.confirm(&player()).unwrap();
        probe.check(DISCOVERED, true);
        assert!(account.authorize(deadline()).is_err());
        probe.check(REVIEWED, false);
        assert!(account.login_expiry().is_none());
        assert!(account.authorize(deadline()).is_err());
        assert!(account.open(LOCAL, deadline()).is_err());
        probe.check(REVIEWED, false);
    }
}

#[test]
fn valid_selection_uses_the_session_once_under_the_earliest_deadline() {
    let mut owner = Discovery::default();
    // Neither the second worker nor a fresh launch grant can extend discovery.
    for earliest in 0..5 {
        let (mut service, probe) = fixture();
        let expires = Instant::now() + Duration::from_secs(10);
        let mut limits = [deadline(); 5];
        limits[earliest] = expires;
        let [discover, consent, session, launch, login] = limits;
        service.discovery.as_mut().unwrap().expires = consent;
        service.identity.as_mut().unwrap().expires = session;
        service.launch.as_mut().unwrap().expires = launch;
        let pending = owner.begin().discover(service, discover).unwrap();
        let mut account = pending.confirm(&player()).unwrap();
        probe.check(DISCOVERED, true);
        let selected = account.authorize(login).unwrap();
        assert_eq!(selected.uuid, player().uuid);
        assert_eq!(selected.name, player().name);
        assert_eq!(account.login_expiry(), Some(expires));
        probe.check(REVIEWED, true);
        assert_eq!(
            account.authorize(deadline()).err(),
            Some(Error::Authorization)
        );
        assert!(account.open(LOCAL, deadline()).is_err());
        probe.check(REVIEWED, false);
    }
}
