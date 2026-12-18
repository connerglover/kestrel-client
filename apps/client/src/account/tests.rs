use super::*;
use std::{
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const CLIENT: [u8; 16] = 0x11223344_5566_4788_99aa_bbccddeeff00_u128.to_be_bytes();
const PROFILE: [u8; 16] = [5; 16];
const PORT: u16 = 49612;

struct Fixture {
    approval: Option<Approval>,
    identity: Option<Identity<Arc<()>>>,
    valid_state: bool,
    cancel_on_redeem: Option<Arc<AtomicBool>>,
    revalidation: Result<Instant, Failure>,
    cancel_on_revalidate: Option<Arc<AtomicBool>>,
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
                session: Arc::new(()),
                profile: Player {
                    uuid: PROFILE,
                    name: "Fixture".into(),
                },
                expires,
                owns_java: true,
                multiplayer: true,
            }),
            valid_state: true,
            cancel_on_redeem: None,
            revalidation: Ok(expires),
            cancel_on_revalidate: None,
            calls: Vec::new(),
        }
    }
}

impl Provider for Fixture {
    type Channel = TcpStream;
    type Session = Arc<()>;

    fn review(&mut self, _: &Limit) -> Result<Approval, Failure> {
        self.calls.push("review");
        self.approval.take().ok_or(Failure::Denied)
    }

    fn browser(
        &mut self,
        request: crate::account::BrowserRequest<'_>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        let url = request.url();
        let port = request.port();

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

    fn redeem(&mut self, _: &str, _: &str, _: &Limit) -> Result<Identity<Self::Session>, Failure> {
        self.calls.push("redeem");
        if let Some(flag) = self.cancel_on_redeem.take() {
            flag.store(true, Ordering::Release);
        }
        self.identity.take().ok_or(Failure::Denied)
    }

    fn revalidate(&mut self, limit: &Limit) -> Result<Instant, Failure> {
        self.calls.push("revalidate");
        limit.check().unwrap();
        if let Some(flag) = self.cancel_on_revalidate.take() {
            flag.store(true, Ordering::Release);
        }
        self.revalidation
    }

    fn open(&mut self, _: SocketAddr, _: &Limit) -> Result<Self::Channel, Failure> {
        panic!("a rejected session reached the connection provider");
    }

    fn join(&mut self, _: Self::Session, _: &Player, _: &str, _: &Limit) -> Result<(), Failure> {
        panic!("a rejected session reached the join provider");
    }
}

#[test]
fn abort_releases_redeemed_session_and_spends_approval() {
    let until = deadline();
    let fixture = Fixture::new(until);
    let session = Arc::downgrade(&fixture.identity.as_ref().unwrap().session);
    let mut local = LocalAccount::new(fixture);
    local.authorize(until).unwrap();
    assert_eq!(session.strong_count(), 1);
    local.abort_login();
    local.abort_login();
    assert_eq!(session.strong_count(), 0);
    assert!(local.login_expiry().is_none());
    assert!(local.open(LOCAL, until).is_err());
    assert!(local.authorize(until).is_err());
    assert_eq!(local.provider.calls, ["review", "browser", "redeem"]);
}

fn check_rejected_open(fixture: Fixture, endpoint: SocketAddr, expected: Error) {
    let until = deadline();
    let session = Arc::downgrade(&fixture.identity.as_ref().unwrap().session);
    let mut local = LocalAccount::new(fixture);
    if let Some(flag) = local.provider.cancel_on_revalidate.clone() {
        local.set_cancellation(Cancellation::from_flag(flag));
    }
    local.authorize(until).unwrap();
    assert_eq!(local.provider.calls, ["review", "browser", "redeem"]);
    assert_eq!(session.strong_count(), 1);

    assert_eq!(local.open(endpoint, until).err(), Some(expected));
    assert_eq!(session.strong_count(), 0);
    assert!(local.login_expiry().is_none());
    assert_eq!(local.open(LOCAL, until).err(), Some(Error::Authorization));
    assert!(local.authorize(until).is_err());
    if endpoint == LOCAL {
        assert_eq!(
            local.provider.calls,
            ["review", "browser", "redeem", "revalidate"]
        );
    } else {
        assert_eq!(local.provider.calls, ["review", "browser", "redeem"]);
    }
}

#[test]
fn expired_or_denied_revalidation_releases_session_before_dial() {
    let mut expired = Fixture::new(deadline());
    expired.revalidation = Ok(Instant::now());
    check_rejected_open(expired, LOCAL, Error::Timeout);

    let mut denied = Fixture::new(deadline());
    denied.revalidation = Err(Failure::Denied);
    check_rejected_open(denied, LOCAL, Error::Authorization);
}

#[test]
fn cancellation_during_revalidation_supersedes_success_and_denial() {
    for result in [Ok(deadline()), Err(Failure::Denied)] {
        let mut fixture = Fixture::new(deadline());
        fixture.revalidation = result;
        fixture.cancel_on_revalidate = Some(Arc::new(AtomicBool::new(false)));
        check_rejected_open(fixture, LOCAL, Error::Closed);
    }
}

#[test]
fn wrong_endpoint_spends_approval_without_revalidation() {
    let mut wrong = LOCAL;
    wrong.set_port(PORT);
    check_rejected_open(Fixture::new(deadline()), wrong, Error::Authorization);
}

#[test]
fn provider_denial_after_expiry_is_a_timeout() {
    let limit = Limit::new(Instant::now() + Duration::from_millis(100));
    let mut entered = false;
    let result = limit.run(|limit| {
        entered = true;
        std::thread::sleep(limit.deadline().saturating_duration_since(Instant::now()));
        Err::<(), _>(Failure::Denied)
    });
    assert!(entered);
    assert_eq!(result, Err(Failure::Timeout));
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_cancellation_during_redemption_supersedes_both_provider_results() {
    use crate::{online::login_until, terrain::Terrain};
    use kestrel_scene::session::Scene;
    use kestrel_studio::capture::{FORMAT, Offscreen};

    let gpu = Offscreen::new().unwrap();
    let terrain = Terrain::load(None, &[]).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 1, *terrain.palette());
    for approved in [false, true] {
        let until = deadline();
        let mut fixture = Fixture::new(until);
        let cancelled = Arc::new(AtomicBool::new(false));
        fixture.cancel_on_redeem = Some(cancelled.clone());
        if !approved {
            fixture.identity = None;
        }
        let mut local = LocalAccount::new(fixture);
        let result = login_until(&mut scene, &mut local, until, Some(cancelled));
        assert_eq!(result.err(), Some(Error::Closed));
        assert_eq!(local.provider.calls, ["review", "browser", "redeem"]);
        assert!(local.login_expiry().is_none());
        assert!(local.open(LOCAL, until).is_err());
        assert!(local.authorize(until).is_err());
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
    let failures: [fn(&mut Identity<Arc<()>>); 5] = [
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
