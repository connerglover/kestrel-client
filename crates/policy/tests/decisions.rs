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
    assert_eq!(b.consume(k, id, &get(), t).unwrap_err(), Error::NotApproved);
    assert_eq!(b.decide(id, Choice::AllowOnce, t), Err(Error::Stale));
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowOnce, t).unwrap();
    assert_eq!(b.pending(t).count(), 0);
    assert_eq!(b.decide(id, Choice::AllowAlways, t), Err(Error::Stale));
    let dispatch = b.consume(k, id, &get(), t).unwrap();
    assert_eq!(b.consume(k, id, &get(), t).unwrap_err(), Error::Stale);
    assert!(dispatch.is_live(t));
    assert_eq!(b.request(k, get(), t), Err(Error::Duplicate));
    drop(dispatch);
    ask(&mut b, k, t);
}

#[test]
fn explicit_denial_never_ask_and_revocation() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::Deny, t).unwrap();
    assert_eq!(b.consume(k, id, &get(), t).unwrap_err(), Error::Stale);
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
        b.consume(k, id, &get(), deadline + REQUEST_TTL)
            .unwrap_err(),
        Error::Expired
    );
    assert_eq!(b.pending(deadline + REQUEST_TTL).count(), 0);
}

#[test]
fn session_changes_invalidate_handles_and_nonpersistent_choices() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowSession, t).unwrap();
    assert!(b.consume(k, id, &get(), t).unwrap().is_live(t));
    let next = ready(&mut b, k, t);
    b.new_session(8);
    assert_eq!(b.consume(k, next, &get(), t).unwrap_err(), Error::Stale);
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
    assert!(b.consume(new, reuse, &get(), t).unwrap().is_live(t));
    let reuse = ready(&mut b, new, t);
    b.revoke(1, Some(8));
    assert_eq!(b.consume(new, reuse, &get(), t).unwrap_err(), Error::Stale);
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
        assert_eq!(b.consume(k, id, &change, t).unwrap_err(), Error::Stale);
    }
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowOnce, t).unwrap();
    assert_eq!(b.consume(other, id, &get(), t).unwrap_err(), Error::Stale);
}

#[test]
fn lockdown_is_terminal_and_risk_policy_changes_clear_all_state() {
    let (mut b, k, t) = fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowAlways, t).unwrap();
    b.disable_expert();
    assert_eq!(
        b.consume(k, id, &get(), t).unwrap_err(),
        Error::ExpertRequired
    );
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

fn dispatch(b: &mut Broker, key: Activation, now: Instant) -> Dispatch {
    let id = ask(b, key, now);
    b.decide(id, Choice::AllowOnce, now).unwrap();
    b.consume(key, id, &get(), now).unwrap()
}

#[test]
fn running_attempts_expire_without_polling_the_queue_and_fail_closed_on_state_loss() {
    let (mut b, key, t) = fixture();
    let first = dispatch(&mut b, key, t);
    let next = t + REQUEST_TTL;
    assert!(!first.is_live(next));
    let second = dispatch(&mut b, key, next);
    b.new_session(8);
    assert!(!second.is_live(next));
    let new = b.activate(install(1), vec![get()], next).unwrap();
    let third = dispatch(&mut b, new, next);
    drop(b);
    assert!(!third.is_live(next));
}

#[test]
fn revocation_cancels_only_matching_attempts_and_lockdown_cancels_all() {
    let (mut b, key, t) = fixture();
    let other = b.activate(install(2), vec![get()], t).unwrap();
    let a = dispatch(&mut b, key, t);
    let z = dispatch(&mut b, other, t);
    b.revoke(1, Some(9));
    assert!(a.is_live(t));
    b.revoke(1, Some(8));
    assert!(!a.is_live(t));
    let replacement = dispatch(&mut b, key, t);
    assert!(!a.is_live(t));
    b.remove(1);
    assert!(!replacement.is_live(t));
    assert!(z.is_live(t));
    b.lockdown();
    assert!(!z.is_live(t));
    assert_eq!(
        b.redirect(
            z,
            Endpoint::new("example.org", "/").unwrap(),
            Data::Empty,
            t
        ),
        Err(Error::Locked)
    );
}

fn hop(index: usize) -> Endpoint {
    Endpoint::new("cdn.example.org", &format!("/pack/{index}")).unwrap()
}

fn target(index: usize) -> Operation {
    Operation::Https {
        destination: hop(index),
        data: Data::Empty,
    }
}

fn redirect_fixture() -> (Broker, Activation, Instant) {
    let mut b = Broker::new(8);
    b.enable_expert(ack(), CONFIRMATION).unwrap();
    let t = Instant::now();
    let mut ops = vec![get()];
    ops.extend((0..=MAX_REDIRECTS).map(target));
    let k = b.activate(install(1), ops, t).unwrap();
    (b, k, t)
}

#[test]
fn redirected_request_rechecks_declared_scope_and_inherits_the_original_deadline() {
    let (mut b, k, t) = redirect_fixture();
    let source = dispatch(&mut b, k, t);
    assert_eq!(
        b.redirect(source, hop(0), Data::PackageVersion, t),
        Err(Error::InvalidScope)
    );
    let source = dispatch(&mut b, k, t);
    let later = t + REQUEST_TTL / 2;
    let Status::Pending(id) = b.redirect(source, hop(0), Data::Empty, later).unwrap() else {
        panic!("approval did not cover the new origin")
    };
    let p = b.pending(later).next().unwrap();
    assert_eq!(p.redirected_from().collect::<Vec<_>>(), [&get()]);
    assert_eq!(p.scope.operation, target(0));
    assert_eq!(p.expires, t + REQUEST_TTL);
    assert_eq!(
        b.decide(id, Choice::AllowAlways, t + REQUEST_TTL),
        Err(Error::Expired)
    );
    assert_eq!(b.grants().count(), 0);
}

#[test]
fn redirects_respect_prior_denial_and_cannot_dispatch_a_non_network_operation() {
    let (mut b, k, t) = redirect_fixture();
    let Status::Pending(id) = b.request(k, target(0), t).unwrap() else {
        panic!()
    };
    b.decide(id, Choice::NeverAsk, t).unwrap();
    let source = dispatch(&mut b, k, t);
    assert_eq!(
        b.redirect(source, hop(0), Data::Empty, t),
        Err(Error::Denied)
    );
    assert_eq!(b.pending(t).count(), 0);
    let media = Operation::ReadLocalMediaTitle;
    let k = b
        .activate(install(2), vec![media.clone(), target(1)], t)
        .unwrap();
    let Status::Pending(id) = b.request(k, media.clone(), t).unwrap() else {
        panic!()
    };
    b.decide(id, Choice::AllowOnce, t).unwrap();
    let source = b.consume(k, id, &media, t).unwrap();
    assert_eq!(
        b.redirect(source, hop(1), Data::Empty, t),
        Err(Error::InvalidScope)
    );
    assert_eq!(b.pending(t).count(), 0);
}

#[test]
fn cancel_and_scope_revocation_follow_redirects_without_affecting_unrelated_grants() {
    let (mut b, k, t) = redirect_fixture();
    let id = ask(&mut b, k, t);
    b.decide(id, Choice::AllowSession, t).unwrap();
    let scope = b.grants().next().unwrap().0.clone();
    let source = b.consume(k, id, &get(), t).unwrap();
    let Status::Pending(pending) = b.redirect(source, hop(0), Data::Empty, t).unwrap() else {
        panic!()
    };
    b.cancel(id);
    assert_eq!(b.decide(pending, Choice::AllowAlways, t), Err(Error::Stale));
    let reuse = ready(&mut b, k, t);
    let source = b.consume(k, reuse, &get(), t).unwrap();
    let Status::Pending(next) = b.redirect(source, hop(0), Data::Empty, t).unwrap() else {
        panic!()
    };
    b.decide(next, Choice::AllowSession, t).unwrap();
    let child = b.consume(k, next, &target(0), t).unwrap();
    b.revoke_scope(&scope);
    assert!(!child.is_live(t));
    assert_eq!(b.redirect(child, hop(1), Data::Empty, t), Err(Error::Stale));
    assert!(matches!(b.request(k, target(0), t), Ok(Status::Ready(_))));
}

#[test]
fn loops_and_long_redirect_chains_stop_without_an_extra_prompt() {
    let (mut b, k, t) = redirect_fixture();
    let source = dispatch(&mut b, k, t);
    let Operation::Https { destination, data } = get() else {
        unreachable!()
    };
    assert_eq!(
        b.redirect(source, destination, data, t),
        Err(Error::InvalidScope)
    );
    let mut source = dispatch(&mut b, k, t);
    for i in 0..MAX_REDIRECTS {
        let Status::Pending(id) = b.redirect(source, hop(i), Data::Empty, t).unwrap() else {
            panic!()
        };
        b.decide(id, Choice::AllowOnce, t).unwrap();
        source = b.consume(k, id, &target(i), t).unwrap();
    }
    assert_eq!(
        b.redirect(source, hop(MAX_REDIRECTS), Data::Empty, t),
        Err(Error::RedirectLimit)
    );
    assert_eq!(b.pending(t).count(), 0);
}

#[test]
fn a_granted_redirect_destination_still_requires_approval_for_new_data() {
    let (mut b, _, t) = fixture();
    let disclosure = Operation::Https {
        destination: hop(0),
        data: Data::PackageVersion,
    };
    let k = b
        .activate(install(2), vec![get(), target(0), disclosure.clone()], t)
        .unwrap();
    let Status::Pending(id) = b.request(k, target(0), t).unwrap() else {
        panic!()
    };
    b.decide(id, Choice::AllowSession, t).unwrap();
    drop(b.consume(k, id, &target(0), t).unwrap());
    let source = dispatch(&mut b, k, t);
    let Status::Ready(next) = b.redirect(source, hop(0), Data::Empty, t).unwrap() else {
        panic!()
    };
    let child = b.consume(k, next, &target(0), t).unwrap();
    let Status::Pending(changed) = b.redirect(child, hop(0), Data::PackageVersion, t).unwrap()
    else {
        panic!()
    };
    assert_eq!(b.pending(t).next().unwrap().scope.operation, disclosure);
    b.decide(changed, Choice::Deny, t).unwrap();
    assert_eq!(
        b.consume(k, changed, &disclosure, t).unwrap_err(),
        Error::Stale
    );
}

#[test]
fn lockdown_invalidates_a_full_queue_across_worker_boundaries() {
    let (mut b, _, t) = fixture();
    let mut running = Vec::new();
    let mut waiting = Vec::new();
    for plugin in 2..=MAX_PENDING as u64 + 1 {
        let key = b.activate(install(plugin), vec![get()], t).unwrap();
        let id = ask(&mut b, key, t);
        match plugin % 3 {
            0 => waiting.push(id),
            1 => b.decide(id, Choice::AllowSession, t).unwrap(),
            _ => {
                b.decide(id, Choice::AllowAlways, t).unwrap();
                running.push(b.consume(key, id, &get(), t).unwrap());
            }
        }
    }
    let extra = b.activate(install(100), vec![get()], t).unwrap();
    assert_eq!(b.request(extra, get(), t), Err(Error::Capacity));
    assert!(running.iter().all(|handle| handle.is_live(t)));
    assert_eq!(b.pending(t).count(), waiting.len());
    std::thread::scope(|scope| {
        scope.spawn(|| b.lockdown());
    });
    assert!(running.iter().all(|handle| !handle.is_live(t)));
    for id in waiting {
        assert_eq!(b.decide(id, Choice::AllowOnce, t), Err(Error::Locked));
    }
    assert_eq!(b.grants().count(), 0);
    assert_eq!(b.pending(t).count(), 0);
}
