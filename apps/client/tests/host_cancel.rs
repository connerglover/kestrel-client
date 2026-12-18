//! Exercise account selection and pending host login without sockets.
use kestrel_client::{
    Error,
    account::{
        Approval, Discovery, DiscoveryApproval, DiscoveryProvider, Failure, Identity, Limit,
        LocalAccount, PendingProfile, Provider,
    },
    host::{self, Pending},
    online::{Account, LocalStream, Player},
    terrain::Terrain,
};
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    io::{self, Read, Write},
    net::SocketAddr,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use winit::window::WindowId;

const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Discover,
    Authorize(Instant),
    Reviewed(Result<(), Failure>),
    Browser,
    Callback(Result<(), Failure>),
    Redeem,
    Open,
    Join,
    Retired,
}

struct Service {
    actions: Sender<Action>,
    proceed: Receiver<()>,
    allow: bool,
}

struct Login {
    actions: Receiver<Action>,
    proceed: Sender<()>,
}

impl Login {
    fn next(&self) -> Action {
        self.actions.recv_timeout(WAIT).unwrap()
    }
}

fn fixture(allow: bool) -> (Service, Login) {
    let (report, actions) = mpsc::channel();
    let (proceed, decision) = mpsc::channel();
    let service = Service {
        actions: report,
        proceed: decision,
        allow,
    };
    (service, Login { actions, proceed })
}

fn player() -> Player {
    Player {
        uuid: [0xab; 16],
        name: String::from("Fixture_189"),
    }
}

impl Account for Service {
    type Channel = NoStream;

    fn authorize(&mut self, deadline: Instant) -> Result<Player, Error> {
        self.actions.send(Action::Authorize(deadline)).unwrap();
        // Return a decision only when the test has performed the host action.
        // A bounded wait lets the worker exit if the test fails first.
        self.proceed.recv_timeout(WAIT).map_err(|_| Error::Closed)?;
        if !self.allow {
            return Err(Error::Authorization);
        }
        Ok(player())
    }

    fn open(&mut self, _: SocketAddr, _: Instant) -> Result<NoStream, Error> {
        self.actions.send(Action::Open).unwrap();
        Err(Error::Authorization)
    }

    fn join(&mut self, _: &Player, _: &str, _: Instant) -> Result<(), Error> {
        self.actions.send(Action::Join).unwrap();
        Err(Error::Authorization)
    }
}

impl DiscoveryProvider for Service {
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.actions.send(Action::Discover).unwrap();
        Ok(DiscoveryApproval {
            client_id: [1; 16],
            redirect_port: 49612,
            expires: limit.deadline(),
            service_approved: self.allow,
            account_consent: self.allow,
        })
    }
}

impl Provider for Service {
    type Channel = NoStream;
    type Session = ();

    fn review(&mut self, limit: &Limit) -> Result<Approval, Failure> {
        let player = self
            .authorize(limit.deadline())
            .map_err(|_| Failure::Denied)?;
        // Even a provider returning approval after cancellation must not start a browser.
        self.actions.send(Action::Reviewed(limit.check())).unwrap();
        Ok(Approval {
            client_id: [1; 16],
            redirect_port: 49612,
            selected_profile: player.uuid,
            expires: limit.deadline(),
            service_approved: true,
            account_consent: true,
            isolated_server: true,
        })
    }

    fn browser(
        &mut self,
        request: kestrel_client::account::BrowserRequest<'_>,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, Failure> {
        let url = request.url();
        let port = request.port();
        let limit = request.limit();
        self.actions.send(Action::Browser).unwrap();
        // Return a valid callback even if the owner cancelled while it was pending.
        self.proceed
            .recv_timeout(WAIT)
            .map_err(|_| Failure::Denied)?;
        self.actions.send(Action::Callback(limit.check())).unwrap();
        let state = url
            .split('&')
            .find_map(|field| field.strip_prefix("state="))
            .expect("authorization request must include state");
        Ok(zeroize::Zeroizing::new(
            format!(
                "GET /kestrel/callback?code=fixture&state={state} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
            )
            .into_bytes(),
        ))
    }

    fn redeem(&mut self, _: &str, _: &str, limit: &Limit) -> Result<Identity<()>, Failure> {
        self.actions.send(Action::Redeem).unwrap();
        Ok(Identity {
            session: (),
            profile: player(),
            expires: limit.deadline(),
            owns_java: true,
            multiplayer: true,
        })
    }

    fn open(&mut self, address: SocketAddr, limit: &Limit) -> Result<NoStream, Failure> {
        Account::open(self, address, limit.deadline()).map_err(|_| Failure::Denied)
    }

    fn join(&mut self, (): (), player: &Player, hash: &str, limit: &Limit) -> Result<(), Failure> {
        Account::join(self, player, hash, limit.deadline()).map_err(|_| Failure::Denied)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.actions.send(Action::Retired);
    }
}

// Authorization is the last valid account operation in these tests.
enum NoStream {}

impl Read for NoStream {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        match *self {}
    }
}

impl Write for NoStream {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match *self {}
    }

    fn flush(&mut self) -> io::Result<()> {
        match *self {}
    }
}

impl LocalStream for NoStream {
    fn peer(&self) -> io::Result<SocketAddr> {
        match *self {}
    }

    fn set_limit(&mut self, _: Duration) -> io::Result<()> {
        match *self {}
    }

    fn start_play(&mut self) -> io::Result<()> {
        match *self {}
    }
}

fn start<A: Account<Channel = NoStream> + Send + 'static>(
    gpu: &Offscreen,
    budget: Duration,
    allow: bool,
    wrap: fn(Service) -> A,
) -> (Pending<impl Read + Write + Send + use<A>>, Login, Instant) {
    let (service, login) = fixture(allow);
    let terrain = Terrain::load(None, &[]).unwrap();
    let deadline = Instant::now() + budget;
    let pending = host::begin(
        WindowId::dummy(),
        gpu.device(),
        FORMAT,
        terrain,
        wrap(service),
        deadline,
    )
    .unwrap();
    assert_eq!(login.next(), Action::Authorize(deadline));
    (pending, login, deadline)
}

#[test]
fn discovery_cancelled_during_browser_discards_callback_before_redeem() {
    let (service, login) = fixture(true);
    let mut discovery = Discovery::default();
    let attempt = discovery.begin();
    let deadline = Instant::now() + WAIT;
    let worker = thread::spawn(move || attempt.discover(service, deadline).err());
    assert_eq!(login.next(), Action::Discover);
    assert_eq!(login.next(), Action::Browser);
    discovery.cancel();
    login.proceed.send(()).unwrap();
    assert_eq!(worker.join().unwrap(), Some(Failure::Cancelled));
    assert_eq!(login.next(), Action::Callback(Err(Failure::Cancelled)));
    assert_eq!(login.next(), Action::Retired);
}

fn discover(discovery: &mut Discovery, deadline: Instant) -> (PendingProfile<Service>, Login) {
    let (service, login) = fixture(true);
    login.proceed.send(()).unwrap();
    let pending = discovery.begin().discover(service, deadline).unwrap();
    assert_eq!(login.next(), Action::Discover);
    assert_eq!(login.next(), Action::Browser);
    assert_eq!(login.next(), Action::Callback(Ok(())));
    assert_eq!(login.next(), Action::Redeem);
    (pending, login)
}

#[test]
fn switching_accounts_invalidates_pending_confirmation_even_for_matching_profile() {
    let mut discovery = Discovery::default();
    let (pending, login) = discover(&mut discovery, Instant::now() + WAIT);
    let selected = player();
    assert_eq!(pending.profile().uuid, selected.uuid);
    assert_eq!(pending.profile().name, selected.name);
    let _replacement = discovery.begin();
    assert_eq!(pending.confirm(&selected).err(), Some(Failure::Cancelled));
    assert_eq!(login.next(), Action::Retired);
}

#[test]
fn dropping_discovery_after_launch_review_prevents_open() {
    let mut discovery = Discovery::default();
    let deadline = Instant::now() + WAIT;
    let (pending, login) = discover(&mut discovery, deadline);
    let mut account = pending.confirm(&player()).unwrap();
    login.proceed.send(()).unwrap();
    assert_eq!(account.authorize(deadline).unwrap().uuid, player().uuid);
    assert_eq!(login.next(), Action::Authorize(deadline));
    assert_eq!(login.next(), Action::Reviewed(Ok(())));

    drop(discovery);
    let endpoint = "127.0.0.1:25565".parse().unwrap();
    assert!(matches!(
        account.open(endpoint, deadline),
        Err(Error::Closed)
    ));
    assert!(account.login_expiry().is_none());
    drop(account);
    assert_eq!(login.next(), Action::Retired);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_revoked_selection_stops_host_while_launch_review_is_pending() {
    let gpu = Offscreen::new().unwrap();
    let mut discovery = Discovery::default();
    let deadline = Instant::now() + WAIT;
    let (profile, login) = discover(&mut discovery, deadline);
    let mut pending = host::begin(
        WindowId::dummy(),
        gpu.device(),
        FORMAT,
        Terrain::load(None, &[]).unwrap(),
        profile.confirm(&player()).unwrap(),
        deadline,
    )
    .unwrap();
    assert_eq!(login.next(), Action::Authorize(deadline));
    discovery.cancel();
    // The host must stop waiting even before the provider returns.
    assert!(matches!(
        pending.take_ready(),
        Err(host::Error::Client(Error::Closed))
    ));
    login.proceed.send(()).unwrap();
    assert_eq!(login.next(), Action::Reviewed(Err(Failure::Cancelled)));
    assert_eq!(login.next(), Action::Retired);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_dropping_pending_login_cancels_review_before_browser() {
    let gpu = Offscreen::new().unwrap();
    let (pending, login, deadline) = start(&gpu, WAIT, true, LocalAccount::new);
    drop(pending);
    login.proceed.send(()).unwrap();
    assert_eq!(login.next(), Action::Reviewed(Err(Failure::Cancelled)));
    assert_eq!(login.next(), Action::Retired);
    assert!(
        Instant::now() < deadline,
        "cancellation must precede expiry"
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_dropping_pending_login_prevents_open_after_authorization() {
    let gpu = Offscreen::new().unwrap();
    let (mut pending, login, deadline) = start(&gpu, WAIT, true, std::convert::identity);
    assert!(matches!(pending.take_ready(), Ok(None)));

    drop(pending);
    login.proceed.send(()).unwrap();
    assert_eq!(login.next(), Action::Retired);
    assert!(
        Instant::now() < deadline,
        "cancellation must precede expiry"
    );
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pending_login_expires_while_authorization_is_in_flight() {
    let gpu = Offscreen::new().unwrap();
    let (mut pending, login, deadline) =
        start(&gpu, Duration::from_secs(2), true, std::convert::identity);
    assert!(matches!(pending.take_ready(), Ok(None)));

    thread::sleep(deadline.saturating_duration_since(Instant::now()));
    assert!(matches!(
        pending.take_ready(),
        Err(host::Error::Client(Error::Timeout))
    ));
    login.proceed.send(()).unwrap();
    assert_eq!(login.next(), Action::Retired);
    assert!(matches!(
        pending.take_ready(),
        Err(host::Error::Client(Error::Timeout))
    ));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pending_login_hands_off_denial_once() {
    let gpu = Offscreen::new().unwrap();
    let (mut pending, login, deadline) = start(&gpu, WAIT, false, std::convert::identity);
    assert!(matches!(pending.take_ready(), Ok(None)));

    login.proceed.send(()).unwrap();
    assert_eq!(login.next(), Action::Retired);
    loop {
        match pending.take_ready() {
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(1)),
            Err(host::Error::Client(Error::Authorization)) => break,
            _ => panic!("expected the completed authorization denial"),
        }
    }
    assert!(matches!(pending.take_ready(), Err(host::Error::Worker)));
}
