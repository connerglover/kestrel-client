use super::*;
use kestrel_protocol::pose::Join;

const SPAWN: Pose = Pose {
    feet: [4.5, 3., 15.5],
    yaw: 0.,
    pitch: 0.,
};
const MOVED: Pose = Pose {
    feet: [4.5, 3., 15.6],
    ..SPAWN
};

fn spawned() -> Trial {
    let mut trial = Trial::default();
    trial.event(
        Event::Join(Join {
            dimension: 0,
            game_mode: 0,
            entity_id: 3,
            hardcore: false,
            difficulty: 1,
            max_players: 2,
            reduced_debug: false,
        }),
        None,
    );
    trial.event(Event::Correction, Some(SPAWN));
    trial
}

fn held_sample() -> Trial {
    let mut trial = spawned();
    trial.input(&Input::Key(Key::Forward, true));
    trial.sample(1.);
    trial
}

#[test]
fn an_unsampled_tap_is_neither_a_hold_nor_an_idle_reconnect() {
    let mut trial = spawned();
    trial.sample(0.);
    trial.input(&Input::Key(Key::Forward, true));
    trial.input(&Input::Key(Key::Forward, false));
    trial.flushed(SPAWN); // Earlier idle proposal, delayed until after release.
    trial.sample(0.);
    trial.flushed(SPAWN);
    assert!(trial.finish().is_none());
}

#[test]
fn a_translated_flush_requires_its_own_forward_sample() {
    let mut idle = spawned();
    idle.sample(0.);
    idle.flushed(MOVED);
    idle.sample(0.);
    idle.flushed(MOVED);
    assert!(idle.finish().is_none());

    let mut replayed = held_sample();
    replayed.flushed(SPAWN); // A blocked step consumes the proposal too.
    replayed.flushed(MOVED);
    replayed.input(&Input::Key(Key::Forward, false));
    replayed.sample(0.);
    replayed.flushed(MOVED);
    assert!(replayed.finish().is_none());
}

#[test]
fn a_correction_cannot_reuse_an_unflushed_idle_sample() {
    let mut trial = spawned();
    trial.sample(0.); // Without support the transport queues no proposal.
    trial.event(Event::Correction, Some(MOVED));
    trial.flushed(MOVED);
    assert!(trial.finish().is_none());
}

#[test]
fn a_missing_held_direction_interrupts_the_walk() {
    let mut trial = held_sample();
    trial.flushed(MOVED);
    trial.sample(0.);
    trial.flushed(MOVED);
    trial.input(&Input::Key(Key::Forward, false));
    trial.sample(0.);
    trial.flushed(MOVED);
    assert!(trial.finish().is_none());
}

#[test]
fn release_before_last_step_flush_needs_a_later_stationary_flush() {
    let mut prior = spawned();
    prior.sample(0.);
    prior.input(&Input::Key(Key::Forward, true));
    prior.input(&Input::Key(Key::Forward, false));
    prior.flushed(SPAWN);
    assert!(prior.finish().is_none());

    let release = || {
        let mut trial = held_sample();
        trial.input(&Input::Key(Key::Forward, false));
        // The final movement's write was blocked until after the key release.
        trial.flushed(MOVED);
        trial
    };
    assert!(release().finish().is_none());
    // Even an earlier stationary proposal (walking into a wall) cannot
    // stand in for the idle sample taken after release.
    let mut blocked_at_wall = held_sample();
    blocked_at_wall.input(&Input::Key(Key::Forward, false));
    blocked_at_wall.flushed(SPAWN);
    assert!(blocked_at_wall.finish().is_none());
    let mut still_queued = release();
    still_queued.sample(0.);
    assert!(still_queued.finish().is_none());

    let mut complete = release();
    complete.sample(0.);
    complete.flushed(MOVED);
    let report = complete.finish().unwrap();
    assert_eq!((report.held_ticks, report.steps), (1, 1));
    assert!(report.released);
    assert_eq!(report.final_feet, MOVED.feet);
}

#[test]
fn unsupported_and_obstructed_samples_count_held_time_only() {
    let mut trial = held_sample(); // Unsupported footing produced no outbound proposal.
    trial.sample(1.);
    trial.flushed(SPAWN); // Obstructed movement produced only the ground flag.
    trial.input(&Input::Key(Key::Forward, false));
    trial.sample(0.);
    trial.flushed(SPAWN);
    let report = trial.finish().unwrap();
    assert_eq!((report.held_ticks, report.steps), (2, 0));
    assert!(report.released);
    assert_eq!(report.final_feet, SPAWN.feet);
}

#[test]
fn an_interrupted_hold_cannot_be_completed_by_a_later_release() {
    let mut trials = Vec::new();
    for input in [
        Input::Focus(false),
        Input::Key(Key::Right, true),
        Input::Key(Key::Forward, true),
    ] {
        let mut trial = held_sample();
        trial.input(&input);
        trials.push(trial);
    }
    let mut respawned = held_sample();
    respawned.event(Event::Respawn, None);
    respawned.event(Event::Correction, Some(SPAWN));
    trials.push(respawned);

    for mut trial in trials {
        trial.input(&Input::Focus(true));
        trial.input(&Input::Key(Key::Forward, false));
        trial.sample(0.);
        trial.flushed(SPAWN);
        assert!(trial.finish().is_none());
    }
}

#[test]
fn idle_reconnect_requires_a_flushed_idle_sample() {
    assert!(spawned().finish().is_none());
    let mut pending = spawned();
    pending.sample(0.);
    assert!(pending.finish().is_none());

    let mut complete = spawned();
    complete.sample(0.);
    complete.flushed(SPAWN);
    let report = complete.finish().unwrap();
    assert_eq!(
        (report.held_ticks, report.steps, report.corrections),
        (0, 0, 0)
    );
    assert!(!report.released);
}

#[test]
fn losing_support_or_receiving_a_correction_requires_a_new_stationary_flush() {
    for walking in [false, true] {
        for correction in [false, true] {
            let pose = if walking { MOVED } else { SPAWN };
            let interrupted = || {
                let mut trial = if walking {
                    let mut t = held_sample();
                    t.flushed(MOVED);
                    t.input(&Input::Key(Key::Forward, false));
                    t
                } else {
                    spawned()
                };
                trial.sample(0.);
                trial.flushed(pose);
                if correction {
                    // Even an unchanged correction is a new server decision.
                    trial.event(Event::Correction, Some(pose));
                } else {
                    trial.lost_support();
                    trial.event(Event::Terrain, Some(pose)); // Floor restored.
                }
                trial
            };
            assert!(interrupted().finish().is_none());
            let mut waiting = interrupted();
            waiting.sample(0.);
            assert!(waiting.finish().is_none());

            let mut resumed = interrupted();
            resumed.sample(0.);
            resumed.flushed(pose);
            let report = resumed.finish().unwrap();
            assert_eq!(report.final_feet, pose.feet);
            assert_eq!(report.corrections, u32::from(correction));
            assert_eq!(report.held_ticks, u32::from(walking));
            assert_eq!(report.steps, u32::from(walking));
            assert_eq!(report.released, walking);
        }
    }
}

#[test]
fn support_loss_during_a_hold_preserves_samples_without_inventing_steps() {
    let mut trial = held_sample();
    trial.lost_support();
    trial.sample(1.);
    trial.flushed(MOVED);
    trial.input(&Input::Key(Key::Forward, false));
    trial.sample(0.);
    trial.flushed(MOVED);
    let report = trial.finish().unwrap();
    assert_eq!((report.held_ticks, report.steps), (2, 1));
    assert!(report.released);
}

#[test]
fn later_corrections_update_final_feet_without_counting_as_steps() {
    let mut trial = spawned();
    // Include a correction that repeats the current pose: count the server
    // event regardless of whether it changes position.
    trial.event(Event::Correction, Some(SPAWN));
    trial.event(Event::Correction, Some(MOVED));
    trial.sample(0.);
    trial.flushed(MOVED);
    let report = trial.finish().unwrap();
    assert_eq!(report.spawn, SPAWN);
    assert_eq!(report.final_feet, MOVED.feet);
    assert_eq!((report.corrections, report.steps), (2, 0));
}

#[test]
fn interaction_disqualifies_pending_and_settled_walks_and_idle_reconnects() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Click {
        None,
        BeforeFlush,
        BeforeSettlement,
        Settled,
    }

    for walking in [false, true] {
        for click in [
            Click::None,
            Click::BeforeFlush,
            Click::BeforeSettlement,
            Click::Settled,
        ] {
            let (mut trial, pose) = if walking {
                (held_sample(), MOVED)
            } else {
                let mut idle = spawned();
                idle.sample(0.);
                (idle, SPAWN)
            };
            if click == Click::BeforeFlush {
                trial.interaction();
            }
            trial.flushed(pose);
            if walking {
                trial.input(&Input::Key(Key::Forward, false));
            }
            trial.sample(0.);
            if click == Click::BeforeSettlement {
                trial.interaction();
            }
            trial.flushed(pose);
            if click == Click::Settled {
                trial.interaction();
            }
            // A later correction and stationary flush cannot restore the trial.
            trial.event(Event::Correction, Some(pose));
            trial.sample(0.);
            trial.flushed(pose);
            assert_eq!(
                trial.finish().is_some(),
                click == Click::None,
                "walking={walking}, click={click:?}"
            );
        }
    }
}

#[test]
fn consecutive_interactions_cannot_restart_a_trial() {
    let mut trial = spawned();
    // Both attack and use reach the same recorder before any wire output.
    trial.interaction();
    trial.interaction();
    trial.input(&Input::Key(Key::Forward, true));
    trial.sample(1.);
    trial.flushed(MOVED);
    trial.input(&Input::Key(Key::Forward, false));
    trial.sample(0.);
    trial.flushed(MOVED);
    assert!(trial.finish().is_none());
}

#[test]
fn either_sneak_transition_disqualifies_a_walk_or_idle_reconnect() {
    for walking in [false, true] {
        for sneak in [None, Some(true), Some(false)] {
            let (mut trial, pose) = if walking {
                (held_sample(), MOVED)
            } else {
                (spawned(), SPAWN)
            };
            if let Some(held) = sneak {
                trial.input(&Input::Sneak(held));
            }
            if walking {
                trial.flushed(pose);
                trial.input(&Input::Key(Key::Forward, false));
            }
            trial.sample(0.);
            trial.flushed(pose);
            assert_eq!(trial.finish().is_some(), sneak.is_none());
        }
    }
}
