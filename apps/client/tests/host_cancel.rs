//! Exercise a pending host login with an offscreen device and no sockets.
use kestrel_client::{
    Error,
    account::{Approval, Failure, Identity, Limit, LocalAccount, Provider},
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
    Authorize(Instant),
    Reviewed(Result<(), Failure>),
    Browser,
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
        Ok(Player {
            uuid: [0xab; 16],
            name: String::from("Fixture_189"),
        })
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
        _: &str,
        _: u16,
        _: &Limit,
    ) -> Result<zeroize::Zeroizing<Vec<u8>>, Failure> {
        self.actions.send(Action::Browser).unwrap();
        Err(Failure::Denied)
    }

    fn redeem(&mut self, _: &str, _: &str, _: &Limit) -> Result<Identity<()>, Failure> {
        self.actions.send(Action::Redeem).unwrap();
        Err(Failure::Denied)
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
    let (report, actions) = mpsc::channel();
    let (proceed, decision) = mpsc::channel();
    let service = Service {
        actions: report,
        proceed: decision,
        allow,
    };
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
    let login = Login { actions, proceed };
    assert_eq!(login.next(), Action::Authorize(deadline));
    (pending, login, deadline)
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
