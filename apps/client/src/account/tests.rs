use super::*;
use std::{net::TcpStream, time::Duration};

const CLIENT: [u8; 16] = 0x11223344_5566_4788_99aa_bbccddeeff00_u128.to_be_bytes();
const PROFILE: [u8; 16] = [5; 16];
const PORT: u16 = 49612;

struct Fixture {
    approval: Option<Approval>,
    identity: Option<Identity<()>>,
    valid_state: bool,
    calls: Vec<&'static str>,
}

impl Fixture {
    fn new(expires: Instant) -> Self {
        Self {
            approval: Some(Approval {
                client_id: CLIENT,
                redirect_port: PORT,
                selected_profile: PROFILE,
                expires,
                service_approved: true,
                account_consent: true,
                isolated_server: true,
            }),
            identity: Some(Identity {
                session: (),
                profile: Player {
                    uuid: PROFILE,
                    name: "Fixture".into(),
                },
                expires,
                owns_java: true,
                multiplayer: true,
            }),
            valid_state: true,
            calls: Vec::new(),
        }
    }
}

impl Provider for Fixture {
    type Channel = TcpStream;
    type Session = ();

    fn review(&mut self, _: &Limit) -> Result<Approval, Failure> {
        self.calls.push("review");
        self.approval.take().ok_or(Failure::Denied)
    }

    fn browser(&mut self, url: &str, port: u16, _: &Limit) -> Result<Zeroizing<Vec<u8>>, Failure> {
        self.calls.push("browser");
        assert_eq!(port, PORT);
        let state = if self.valid_state {
            url.split_once("&state=")
                .and_then(|(_, fields)| fields.split_once('&'))
                .map(|(state, _)| state)
                .expect("fixture authorization request has state")
        } else {
            "unrelated-state"
        };
        Ok(Zeroizing::new(
            format!(
                "GET {}?code=fixture&state={state} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n",
                callback::PATH,
            )
            .into_bytes(),
        ))
    }

    fn redeem(&mut self, _: &str, _: &str, _: &Limit) -> Result<Identity<()>, Failure> {
        self.calls.push("redeem");
        self.identity.take().ok_or(Failure::Denied)
    }

    fn open(&mut self, _: SocketAddr, _: &Limit) -> Result<Self::Channel, Failure> {
        panic!("a rejected session reached the connection provider");
    }

    fn join(&mut self, _: (), _: &Player, _: &str, _: &Limit) -> Result<(), Failure> {
        panic!("a rejected session reached the join provider");
    }
}

fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn check_denied(fixture: Fixture, until: Instant, calls: &[&str]) {
    let mut local = LocalAccount::new(fixture);
    assert!(local.authorize(until).is_err());
    assert!(local.open(LOCAL, until).is_err());
    assert_eq!(local.provider.calls, calls);
}

#[test]
fn review_failures_stop_before_the_browser() {
    let until = deadline();
    let mut denied = Fixture::new(until);
    denied.approval = None;
    check_denied(denied, until, &["review"]);

    let failures: [fn(&mut Approval); 9] = [
        |approval| approval.service_approved = false,
        |approval| approval.account_consent = false,
        |approval| approval.isolated_server = false,
        |approval| approval.client_id = [0; 16],
        |approval| approval.redirect_port = 0,
        |approval| approval.redirect_port = 1023,
        |approval| approval.redirect_port = LOCAL.port(),
        |approval| approval.selected_profile = [0; 16],
        |approval| approval.expires = Instant::now(),
    ];
    for invalidate in failures {
        let mut fixture = Fixture::new(until);
        invalidate(fixture.approval.as_mut().unwrap());
        check_denied(fixture, until, &["review"]);
    }
}

#[test]
fn unmatched_callback_state_cannot_redeem_or_retry() {
    let until = deadline();
    let mut fixture = Fixture::new(until);
    fixture.valid_state = false;
    let mut local = LocalAccount::new(fixture);
    assert_eq!(local.authorize(until).err(), Some(Error::Authorization));
    assert_eq!(local.provider.calls, ["review", "browser"]);

    // The backend could approve a fresh review. This account is still spent.
    local.provider = Fixture::new(until);
    assert!(local.authorize(until).is_err());
    assert!(local.open(LOCAL, until).is_err());
    assert!(local.provider.calls.is_empty());
}

#[test]
fn signed_server_hash_is_canonical_and_bounded() {
    for good in [
        "0",
        "b",
        "-f",
        "7fffffffffffffffffffffffffffffffffffffff",
        "-8000000000000000000000000000000000000000",
    ] {
        assert!(signed_hash(good));
    }
    for bad in [
        "",
        "-",
        "-0",
        "00",
        "aB",
        "+1",
        "1 ",
        "1\n",
        "0x1",
        "é",
        "8000000000000000000000000000000000000000",
        "-8000000000000000000000000000000000000001",
        "11111111111111111111111111111111111111111",
    ] {
        assert!(!signed_hash(bad));
    }
}

#[test]
fn wire_deadline_never_outlives_the_grant_session_or_worker() {
    let earliest = deadline();
    let later = earliest + Duration::from_secs(10);
    for (grant, session, worker) in [
        (earliest, later, later),
        (later, earliest, later),
        (later, later, earliest),
    ] {
        let mut fixture = Fixture::new(grant);
        fixture.identity.as_mut().unwrap().expires = session;
        let mut account = LocalAccount::new(fixture);
        account.authorize(worker).unwrap();
        assert_eq!(account.login_expiry(), Some(earliest));
    }
}

#[test]
fn invalid_or_ineligible_redeemed_identity_cannot_dial() {
    let until = deadline();
    let failures: [fn(&mut Identity<()>); 5] = [
        |identity| identity.profile.uuid = [9; 16],
        |identity| identity.profile.name = "Invalid Name".into(),
        |identity| identity.expires = Instant::now(),
        |identity| identity.owns_java = false,
        |identity| identity.multiplayer = false,
    ];
    for invalidate in failures {
        let mut fixture = Fixture::new(until);
        invalidate(fixture.identity.as_mut().unwrap());
        check_denied(fixture, until, &["review", "browser", "redeem"]);
    }
}
