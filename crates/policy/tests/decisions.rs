use kestrel_policy::*;
use std::time::Instant;

fn ack() -> Acknowledgment {
    Acknowledgment {
        reached_end: true,
        device_and_data: true,
        privacy_and_account: true,
        emergency_lockdown: true,
    }
}

fn install(plugin: u64) -> Installation {
    Installation {
        plugin,
        generation: 1,
        package_digest: [1; 32],
        publisher_digest: [7; 32],
    }
}

fn https(name: &str, path: &str, data: Data) -> Operation {
    Operation::Https {
        destination: Endpoint::new(name, path).unwrap(),
        data,
    }
}
fn get() -> Operation {
    https("assets.example.org", "/packs", Data::Empty)
}

fn fixture() -> (Broker, Activation, Instant) {
    let mut broker = Broker::new(8);
    let now = Instant::now();
    broker.enable_expert(ack(), CONFIRMATION).unwrap();
    let key = broker
        .activate(install(1), vec![get(), Operation::ReadLocalMediaTitle], now)
        .unwrap();
    (broker, key, now)
}

fn ask(b: &mut Broker, k: Activation, t: Instant) -> RequestId {
    let Status::Pending(id) = b.request(k, get(), t).unwrap() else {
        panic!("expected a prompt")
    };
    id
}

fn ready(b: &mut Broker, k: Activation, t: Instant) -> RequestId {
    let Status::Ready(id) = b.request(k, get(), t).unwrap() else {
        panic!("expected approved scope")
    };
    id
}

#[test]
fn expert_acknowledgments_and_phrase_are_all_required() {
    let mut b = Broker::new(0);
    for bad in [
        Acknowledgment {
            reached_end: false,
            ..ack()
        },
        Acknowledgment {
            device_and_data: false,
            ..ack()
        },
        Acknowledgment {
            privacy_and_account: false,
            ..ack()
        },
        Acknowledgment {
            emergency_lockdown: false,
            ..ack()
        },
    ] {
        assert_eq!(
            b.enable_expert(bad, CONFIRMATION),
            Err(Error::ExpertRequired)
        );
    }
    assert_eq!(b.enable_expert(ack(), ""), Err(Error::ExpertRequired));
    assert_eq!(
        b.activate(install(1), vec![get()], Instant::now()),
        Err(Error::ExpertRequired)
    );
    assert_eq!(b.pending(Instant::now()).count(), 0);
}

#[test]
fn endpoint_is_canonical_and_excludes_ambiguous_forms() {
    assert_eq!(get(), https("ASSETS.Example.ORG", "/packs", Data::Empty));
    for host in [
        "localhost",
        "127.0.0.1",
        "[::1]",
        "user@site.example.org",
        "site.example.org:80",
        "example.org.",
        "a..org",
        "a.local",
        "â.org",
        "a-.org",
        "-b.org",
        "a.example.org\\",
        "0x7f000001",
    ] {
        assert_eq!(Endpoint::new(host, "/"), Err(Error::InvalidScope), "{host}");
    }
    for path in [
        "",
        "../packs",
        "//site.example.org",
        "/./packs",
        "/a/../b",
        "/packs?q",
        "/packs#foo",
        "/%2f",
        "/ümlaut",
        "/a\\b",
    ] {
        assert_eq!(
            Endpoint::new("example.org", path),
            Err(Error::InvalidScope),
            "{path}"
        );
    }
}

#[test]
fn no_work_precedes_approval_and_once_cannot_be_replayed() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    assert_eq!(b.pending(t).next().unwrap().scope.operation, get());
    assert_eq!(b.request(k, get(), t), Err(Error::Duplicate));
    assert_eq!(b.consume(k, id, &get(), t), Err(Error::NotApproved));
    assert_eq!(b.decide(id, Choice::AllowOnce, t), Err(Error::Stale));
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowOnce, t).unwrap();
    assert_eq!(b.pending(t).count(), 0);
    assert_eq!(b.decide(id, Choice::AllowAlways, t), Err(Error::Stale));
    b.consume(k, id, &get(), t).unwrap();
    assert_eq!(b.consume(k, id, &get(), t), Err(Error::Stale));
    ask(&mut b, k, t);
}

#[test]
fn explicit_denial_never_ask_and_revocation() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::Deny, t).unwrap();
    assert_eq!(b.consume(k, id, &get(), t), Err(Error::Stale));
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::NeverAsk, t).unwrap();
    assert_eq!(b.request(k, get(), t), Err(Error::Denied));
    let scope = b.grants().next().unwrap().0.clone();
    b.revoke_scope(&scope);
    ask(&mut b, k, t);
}

#[test]
fn pending_and_ready_requests_expire_or_cancel() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    let deadline = t + REQUEST_TTL;
    assert_eq!(
        b.decide(id, Choice::AllowAlways, deadline),
        Err(Error::Expired)
    );
    let id = ask(&mut b, k, deadline);
    b.cancel(id);
    assert_eq!(b.decide(id, Choice::AllowOnce, deadline), Err(Error::Stale));
    let id = ask(&mut b, k, deadline);
    b.decide(id, Choice::AllowOnce, deadline).unwrap();
    assert_eq!(
        b.consume(k, id, &get(), deadline + REQUEST_TTL),
        Err(Error::Expired)
    );
    assert_eq!(b.pending(deadline + REQUEST_TTL).count(), 0);
}

#[test]
fn session_changes_invalidate_handles_and_nonpersistent_choices() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowSession, t).unwrap();
    b.consume(k, id, &get(), t).unwrap();
    let next = ready(&mut b, k, t);
    b.new_session(8);
    assert_eq!(b.consume(k, next, &get(), t), Err(Error::Stale));
    assert_eq!(b.request(k, get(), t), Err(Error::Stale));
    let new = b.activate(install(1), vec![get()], t).unwrap();
    ask(&mut b, new, t);
}

#[test]
fn persistent_choices_are_narrow_and_cannot_follow_updates_or_profiles() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowAlways, t).unwrap();
    b.new_session(9);
    let other = b.activate(install(1), vec![get()], t).unwrap();
    ask(&mut b, other, t);
    for changed in [
        Installation {
            generation: 2,
            ..install(1)
        },
        Installation {
            package_digest: [14; 32],
            ..install(1)
        },
        Installation {
            publisher_digest: [0; 32],
            ..install(1)
        },
        install(2),
    ] {
        b.new_session(8);
        let fresh = b.activate(changed, vec![get()], t).unwrap();
        ask(&mut b, fresh, t);
    }
    b.new_session(8);
    let new = b.activate(install(1), vec![get()], t).unwrap();
    let reuse = ready(&mut b, new, t);
    b.revoke(1, Some(9));
    b.consume(new, reuse, &get(), t).unwrap();
    let reuse = ready(&mut b, new, t);
    b.revoke(1, Some(8));
    assert_eq!(b.consume(new, reuse, &get(), t), Err(Error::Stale));
    ask(&mut b, new, t);
    b.remove(1);
    assert_eq!(b.request(new, get(), t), Err(Error::Stale));
}

#[test]
fn redirects_paths_disclosures_and_other_plugins_need_independent_decisions() {
    let (mut b, k, t) = fixture();
    let other = b.activate(install(2), vec![get()], t).unwrap();
    assert_eq!(
        b.request(k, Operation::ReadSelectedFile { resource: 34 }, t),
        Err(Error::InvalidScope)
    );
    for change in [
        https("new.example.org", "/packs", Data::Empty),
        https("assets.example.org", "/x", Data::Empty),
        https("assets.example.org", "/packs", Data::PackageVersion),
        Operation::ReadLocalMediaTitle,
    ] {
        let id = ask(&mut b, k, t);
        b.decide(id, Choice::AllowOnce, t).unwrap();
        assert_eq!(b.consume(k, id, &change, t), Err(Error::Stale));
    }
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowOnce, t).unwrap();
    assert_eq!(b.consume(other, id, &get(), t), Err(Error::Stale));
}

#[test]
fn lockdown_is_terminal_and_risk_policy_changes_clear_all_state() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowAlways, t).unwrap();
    b.disable_expert();
    assert_eq!(b.consume(k, id, &get(), t), Err(Error::ExpertRequired));
    assert_eq!(b.grants().count(), 0);
    b.enable_expert(ack(), CONFIRMATION).unwrap();
    let k = b.activate(install(1), vec![get()], t).unwrap();
    let id = ask(&mut b, k, t);
    b.lockdown();
    assert_eq!(b.pending(t).count(), 0);
    assert_eq!(b.decide(id, Choice::AllowOnce, t), Err(Error::Locked));
    b.new_session(4);
    assert_eq!(b.enable_expert(ack(), CONFIRMATION), Err(Error::Locked));
}

#[test]
fn bounded_queue_and_spam_limit() {
    let (mut b, k, t) = fixture();
    for _ in 0..12 {
        let id = ask(&mut b, k, t);
        b.cancel(id);
    }
    assert_eq!(b.request(k, get(), t), Err(Error::RateLimited));
    ask(&mut b, k, t + REQUEST_TTL);
    let t = t + REQUEST_TTL;
    let grants: Vec<_> = (0..5)
        .map(|resource| Operation::ReadSelectedFile { resource })
        .collect();
    for plugin in 2..=9 {
        let key = b.activate(install(plugin), grants.clone(), t).unwrap();
        for op in &grants[..MAX_PER_PLUGIN] {
            if b.pending(t).count() == MAX_PENDING {
                break;
            }
            b.request(key, op.clone(), t).unwrap();
        }
        assert_eq!(b.request(key, grants[4].clone(), t), Err(Error::Capacity));
    }
    assert_eq!(b.pending(t).count(), MAX_PENDING);
    assert_eq!(b.pending(t + REQUEST_TTL).count(), 0);
}
