//! Exercise worker delivery without launching a browser or opening a socket.
use super::{Error, Prepared, Selection, bridge};
use crate::{
    account::{
        Approval, BrowserRequest, DiscoveryApproval, DiscoveryProvider, Failure, Identity, Limit,
        Provider,
    },
    host::{self, Launch},
    online::{Account, Player},
    terrain::Terrain,
    viewport::Options,
};
use std::{
    net::{SocketAddr, TcpStream},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const WAIT: Duration = Duration::from_secs(5);

fn player() -> Player {
    Player {
        uuid: [0x31; 16],
        name: "Fixture".into(),
    }
}

fn plan() -> Launch<()> {
    Launch {
        account: (),
        terrain: Terrain::load(None, &[]).unwrap(),
        resources: None,
        trial: None,
        deadline: Instant::now() + WAIT,
        options: Options {
            eye_height: 1.5,
            fov_y: 1.,
            far: 128.,
            sections: 8,
            upload: Default::default(),
            observe: None,
        },
    }
}

enum Decision {
    Approve,
    ShortSession,
    Panic,
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Waiting,
    Cancelled,
    Browser,
    Redeemed(Instant),
    Released,
}

struct Service {
    events: Sender<Event>,
    proceed: Receiver<Decision>,
    short: bool,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.events.send(Event::Released);
    }
}

impl DiscoveryProvider for Service {
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.events.send(Event::Waiting).unwrap();
        match self.proceed.recv_timeout(WAIT).unwrap() {
            Decision::Approve => {}
            Decision::ShortSession => self.short = true,
            Decision::Panic => panic!("synthetic worker failure"),
        }
        // Simulate a provider that still returns approval after dismissal.
        if limit.check() == Err(Failure::Cancelled) {
            self.events.send(Event::Cancelled).unwrap();
        }
        Ok(DiscoveryApproval {
            client_id: [1; 16],
            redirect_port: 49152,
            expires: limit.deadline(),
            service_approved: true,
            account_consent: true,
        })
    }
}

impl Provider for Service {
    type Session = ();
    type Channel = TcpStream;

    fn browser(&mut self, request: BrowserRequest<'_>) -> Result<Zeroizing<Vec<u8>>, Failure> {
        self.events.send(Event::Browser).unwrap();
        let state = request
            .url()
            .split('&')
            .find_map(|s| s.strip_prefix("state="))
            .unwrap();
        Ok(Zeroizing::new(format!(
            "GET /kestrel/callback?state={state}&code=fixture HTTP/1.1\r\nHost: 127.0.0.1:49152\r\n\r\n"
        ).into_bytes()))
    }

    fn redeem(&mut self, _: &str, _: &str, limit: &Limit) -> Result<Identity<()>, Failure> {
        let expires = if self.short {
            Instant::now() + Duration::from_millis(250)
        } else {
            // Narrow the ticket independently of the outer discovery timeout.
            limit.deadline() - Duration::from_secs(1)
        };
        self.events.send(Event::Redeemed(expires)).unwrap();
        Ok(Identity {
            session: (),
            profile: player(),
            expires,
            owns_java: true,
            multiplayer: true,
        })
    }

    fn review(&mut self, _: &Limit) -> Result<Approval, Failure> {
        panic!("selection began a launch review")
    }
    fn open(&mut self, _: SocketAddr, _: &Limit) -> Result<TcpStream, Failure> {
        panic!("selection opened a game channel")
    }
    fn join(&mut self, _: (), _: &Player, _: &str, _: &Limit) -> Result<(), Failure> {
        panic!("selection attempted a game join")
    }
}

struct Control {
    events: Receiver<Event>,
    proceed: Sender<Decision>,
}

impl Control {
    fn next(&self) -> Event {
        self.events.recv_timeout(WAIT).unwrap()
    }

    fn release(&self, decision: Decision) -> Instant {
        self.proceed.send(decision).unwrap();
        assert_eq!(self.next(), Event::Browser);
        let Event::Redeemed(expires) = self.next() else {
            panic!("expected a redeemed session")
        };
        expires
    }
}

fn start() -> (Selection<Service>, Control) {
    let (report, events) = mpsc::channel();
    let (proceed, wait) = mpsc::channel();
    let service = Service {
        events: report,
        proceed: wait,
        short: false,
    };
    let selection = Selection::start(service, Instant::now() + WAIT).unwrap();
    let control = Control { events, proceed };
    assert_eq!(control.next(), Event::Waiting);
    (selection, control)
}

fn wait_for_offer(selection: &mut Selection<Service>) -> Result<(), Error> {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(offered) = selection.poll()? {
            assert_eq!(offered.uuid, player().uuid);
            assert_eq!(offered.name, player().name);
            return Ok(());
        }
        assert!(Instant::now() < until, "offer was never delivered");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn cancel_or_dismiss_during_review_stops_late_browser_launch() {
    for explicit in [true, false] {
        let (mut selection, control) = start();
        assert!(matches!(selection.poll(), Ok(None)));
        if explicit {
            selection.cancel();
            assert!(matches!(
                selection.poll(),
                Err(Error::Account(Failure::Cancelled))
            ));
        } else {
            drop(selection);
        }
        control.proceed.send(Decision::Approve).unwrap();
        assert_eq!(control.next(), Event::Cancelled);
        assert_eq!(control.next(), Event::Released);
    }
}

#[test]
fn matching_guess_before_poll_cannot_confirm_an_unseen_identity() {
    let (selection, control) = start();
    control.release(Decision::Approve);
    assert!(matches!(
        selection.confirm(&player(), plan()),
        Err(Error::NotReady)
    ));
    assert_eq!(control.next(), Event::Released);
}

#[test]
fn worker_panic_is_reported_without_delivering_an_identity() {
    let (mut selection, control) = start();
    control.proceed.send(Decision::Panic).unwrap();
    assert_eq!(control.next(), Event::Released);
    assert!(matches!(wait_for_offer(&mut selection), Err(Error::Worker)));
}

#[test]
fn poll_rejects_expired_queued_and_already_presented_offers() {
    for presented in [false, true] {
        let (mut selection, control) = start();
        let expires = control.release(Decision::ShortSession);
        if presented {
            wait_for_offer(&mut selection).unwrap();
        }
        thread::sleep(expires.saturating_duration_since(Instant::now()));
        assert!(matches!(
            selection.poll(),
            Err(Error::Account(Failure::Timeout))
        ));
        assert_eq!(control.next(), Event::Released);
    }
}

#[test]
fn mismatched_choice_and_invalid_launch_drop_the_offer() {
    for mismatch in [true, false] {
        let (mut selection, control) = start();
        control.release(Decision::Approve);
        wait_for_offer(&mut selection).unwrap();
        let mut choice = player();
        let mut launch = plan();
        if mismatch {
            choice.uuid[0] ^= 1;
            assert!(matches!(
                selection.confirm(&choice, launch),
                Err(Error::Account(Failure::Denied))
            ));
        } else {
            launch.options.sections = 0;
            assert!(matches!(
                selection.confirm(&choice, launch),
                Err(Error::Host(host::Error::UploadBudget))
            ));
        }
        assert_eq!(control.next(), Event::Released);
    }
}

#[test]
fn prepared_launch_retains_shorter_deadline_profile_revocation_and_settings() {
    for plan_first in [false, true] {
        let (mut selection, control) = start();
        let expires = control.release(Decision::Approve);
        wait_for_offer(&mut selection).unwrap();
        let mut launch = plan();
        let margin = Duration::from_secs(1);
        launch.deadline = if plan_first {
            expires - margin
        } else {
            expires + margin
        };
        let deadline = launch.deadline.min(expires);
        let prepared = selection.confirm(&player(), launch).unwrap();
        let (owner, launch) = prepared.into_parts();
        assert_eq!(launch.deadline, deadline);
        assert_eq!(launch.options.sections, 8);
        let token = launch.account.selection_cancellation();
        assert!(!token.cancelled());
        drop(owner);
        assert!(token.cancelled());
        drop(launch);
        assert_eq!(control.next(), Event::Released);
    }
}

fn prepare() -> (Prepared<Service>, Control) {
    let (mut selection, control) = start();
    control.release(Decision::Approve);
    wait_for_offer(&mut selection).unwrap();
    (selection.confirm(&player(), plan()).unwrap(), control)
}

#[test]
fn bridge_revokes_each_finished_selection_and_dropped_reply_exits() {
    let (first, first_control) = prepare();
    let (owner, launch) = first.into_parts();
    let first_token = launch.account.selection_cancellation();
    drop(launch);
    assert_eq!(first_control.next(), Event::Released);
    let (offers, pending) = mpsc::channel();
    let mut end = bridge::<Service>(owner, |reason, resume| {
        offers.send((reason, resume)).unwrap();
    });
    let (responses, received) = mpsc::channel();
    let reply = || {
        let tx = responses.clone();
        host::Reconnect::new(move |launch| tx.send(launch).map_err(|_| host::Error::Worker))
    };

    assert!(!first_token.cancelled());
    end(host::Ended::Disconnected, reply());
    let (reason, resume) = pending.recv_timeout(WAIT).unwrap();
    assert_eq!(reason, host::Ended::Disconnected);
    assert!(first_token.cancelled());
    let (next, next_control) = prepare();
    resume.open(next).unwrap();
    let next_launch = received.recv_timeout(WAIT).unwrap().unwrap();
    let next_token = next_launch.account.selection_cancellation();
    drop(next_launch);
    assert_eq!(next_control.next(), Event::Released);
    assert!(!next_token.cancelled());

    end(host::Ended::WindowClosed, reply());
    let (reason, resume) = pending.recv_timeout(WAIT).unwrap();
    assert_eq!(reason, host::Ended::WindowClosed);
    assert!(next_token.cancelled());
    drop(resume);
    assert!(received.recv_timeout(WAIT).unwrap().is_none());
    assert!(received.try_recv().is_err());
}

#[test]
fn exiting_event_loop_revokes_queued_or_late_reconnect() {
    for late in [false, true] {
        let (first, _first_control) = prepare();
        let (owner, _) = first.into_parts();
        let (offers, pending) = mpsc::channel();
        let mut end = bridge::<Service>(owner, |_, resume| offers.send(resume).unwrap());
        let (responses, received) = mpsc::channel();
        let reply = host::Reconnect::new(move |launch| {
            responses.send(launch).map_err(|_| host::Error::Worker)
        });
        end(host::Ended::Disconnected, reply);
        let resume = pending.recv_timeout(WAIT).unwrap();
        let (next, control) = prepare();
        let token = next.launch.account.selection_cancellation();
        if late {
            drop(end);
            assert_eq!(resume.open(next), Err(host::Error::Worker));
            assert!(received.recv_timeout(WAIT).unwrap().is_none());
        } else {
            resume.open(next).unwrap();
            assert!(!token.cancelled());
            drop(end);
            assert!(received.recv_timeout(WAIT).unwrap().is_some());
        }
        assert!(token.cancelled());
        assert_eq!(control.next(), Event::Released);
    }
}
