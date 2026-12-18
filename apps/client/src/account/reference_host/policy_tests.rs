use super::*;
use std::time::{Duration, Instant};

pub(super) fn reviewed(expires: Instant) -> ReferenceReview {
    ReferenceReview {
        launch: Approval {
            client_id: [1; 16],
            redirect_port: 49612,
            selected_profile: [2; 16],
            expires,
            service_approved: true,
            account_consent: true,
            isolated_server: true,
        },
        instance: [3; 16],
        owner_started: true,
        listener_verified: true,
        runtime_verified: true,
        logging_verified: true,
        online_mode: true,
    }
}

#[test]
fn each_launch_and_runtime_requirement_is_mandatory() {
    #[track_caller]
    fn denied(change: impl FnOnce(&mut ReferenceReview)) {
        let mut review = reviewed(Instant::now() + Duration::from_secs(60));
        change(&mut review);
        assert_eq!(Binding::checked(&review).err(), Some(Failure::Denied));
    }

    denied(|r| r.launch.service_approved = false);
    denied(|r| r.launch.account_consent = false);
    denied(|r| r.launch.isolated_server = false);
    denied(|r| r.launch.client_id = [0; 16]);
    denied(|r| r.launch.selected_profile = [0; 16]);
    for port in [0, 1023, 25565] {
        denied(|r| r.launch.redirect_port = port);
    }
    denied(|r| r.instance = [0; 16]);
    denied(|r| r.owner_started = false);
    denied(|r| r.listener_verified = false);
    denied(|r| r.runtime_verified = false);
    denied(|r| r.logging_verified = false);
    denied(|r| r.online_mode = false);
}

#[test]
fn binding_tracks_player_application_redirect_and_instance_independently_of_expiry() {
    let expires = Instant::now() + Duration::from_secs(60);
    let original = Binding::checked(&reviewed(expires)).unwrap();
    let changed = |change: fn(&mut ReferenceReview)| {
        let mut review = reviewed(expires);
        change(&mut review);
        Binding::checked(&review).unwrap() != original
    };

    assert!(!changed(|r| r.launch.expires -= Duration::from_secs(1)));
    assert!(changed(|r| r.launch.selected_profile[15] ^= 1));
    assert!(changed(|r| r.launch.client_id[15] ^= 1));
    assert!(changed(|r| r.launch.redirect_port += 1));
    assert!(changed(|r| r.instance[15] ^= 1));
}
