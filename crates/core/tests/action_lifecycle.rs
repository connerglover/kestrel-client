// SPDX-License-Identifier: GPL-3.0-only
//! CAT-02 / PK02. Drive the public action tracker with deterministic delivery
//! order. The host signals worker loss by clearing the tracker. These tests
//! do not measure the watchdog or exercise a live keyboard.

use Action::*;
use kestrel_core::signals::{Action, Actions};

const BINDINGS: [Action; 7] = [Forward, Left, Back, Right, Jump, Attack, Use];

#[test]
fn lost_worker_clears_every_highlight_and_cannot_revive_it_on_restart() {
    let mut keys = Actions::default();
    keys.press(Forward);
    assert_eq!(keys.sample(10), Some(1));
    assert!(keys.accept(10, 1));
    keys.press(Jump);
    let lost = keys.sample(11).unwrap();
    assert_eq!(lost, 17);
    for frame in 12..=15 {
        assert_eq!(keys.sample(frame), None);
        assert_eq!(keys.visible(), 1);
    }

    // Simulated supervisor timeout. No new input is routed while suspended.
    keys.clear();
    assert_eq!(keys.visible(), 0);
    assert!(!keys.accept(11, lost));
    assert_eq!(keys.sample(16), None);
    keys.press(Forward);
    keys.press(Jump);
    assert_eq!(keys.sample(17), Some(lost));
    assert!(!keys.accept(11, lost));
    assert_eq!(keys.visible(), 0);
    assert!(keys.accept(17, lost));
    assert_eq!(keys.visible(), 17);
}

#[test]
fn focus_and_remap_each_cancel_the_previous_request() {
    let mut keys = Actions::default();
    let mut binding = Attack;
    keys.press(binding);
    assert_eq!(keys.sample(4), Some(32));
    keys.clear(); // lost focus
    keys.release(binding);
    assert_eq!(keys.sample(5), None);
    keys.press(binding); // fresh press after focus returns
    assert_eq!(keys.sample(6), Some(32));
    assert!(!keys.accept(4, 32));
    keys.clear(); // binding changed during a hold
    binding = Use;
    keys.release(binding);
    assert_eq!(keys.sample(7), None);
    keys.press(binding);
    assert_eq!(keys.sample(8), Some(64));
    assert!(!keys.accept(6, 32));
    assert!(!keys.accept(8, 32));
    assert_eq!(keys.visible(), 0);
    assert!(keys.accept(8, 64));
    assert_eq!(keys.visible(), 64);
}

#[test]
fn same_frame_repress_needs_fresh_confirmation_only_for_the_released_bit() {
    for (index, action) in BINDINGS.into_iter().enumerate() {
        let mut keys = Actions::default();
        for held in BINDINGS {
            keys.press(held);
        }
        assert_eq!(keys.sample(0), Some(127));
        assert!(keys.accept(0, 127));
        let retained = 127 ^ (1 << index);
        keys.release(action);
        assert_eq!(keys.sample(1), Some(retained));
        keys.press(action);
        assert_eq!(keys.sample(1), None);
        assert_eq!(keys.sample(0), None);
        assert_eq!(keys.sample(2), Some(127));
        assert!(!keys.accept(1, retained));
        assert!(!keys.accept(0, 127));
        assert_eq!(keys.visible(), retained);
        assert!(keys.accept(2, 127));
        assert!(!keys.accept(2, 127));
        assert_eq!(keys.visible(), 127);
    }
}

#[test]
fn every_held_mask_transition_preserves_only_confirmed_continuous_holds() {
    for before in 0_u16..=127 {
        for after in 0_u16..=127 {
            let mut keys = Actions::default();
            for (i, action) in BINDINGS.into_iter().enumerate() {
                if before & (1 << i) != 0 {
                    keys.press(action);
                }
            }
            if before != 0 {
                assert_eq!(keys.sample(10), Some(before));
                assert!(keys.accept(10, before));
            }
            for (i, action) in BINDINGS.into_iter().enumerate() {
                if after & (1 << i) != 0 {
                    keys.press(action);
                } else {
                    keys.release(action);
                }
            }
            assert_eq!(keys.visible(), before & after);
            assert_eq!(keys.sample(11), (after != before).then_some(after));
            assert_eq!(keys.sample(12), None);
            assert!(!keys.accept(12, after));
            assert_eq!(keys.visible(), before & after);
            assert_eq!(keys.accept(11, after), after != before);
            assert_eq!(keys.visible(), after);
        }
    }
}

#[test]
fn frame_numbers_must_not_rewind_even_on_clear() {
    let mut keys = Actions::default();
    keys.press(Left);
    assert_eq!(keys.sample(u64::MAX - 1), Some(2));
    keys.clear();
    keys.press(Left);
    assert_eq!(keys.sample(0), None);
    assert_eq!(keys.sample(u64::MAX - 1), None);
    assert_eq!(keys.sample(u64::MAX), Some(2));
    assert!(!keys.accept(u64::MAX - 1, 2));
    assert!(keys.accept(u64::MAX, 2));
    keys.release(Left);
    assert_eq!(keys.visible(), 0);
    assert_eq!(keys.sample(0), None);
}
