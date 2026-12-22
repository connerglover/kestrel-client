// SPDX-License-Identifier: GPL-3.0-only
//! SDK-01 / PK02. Drive mapped transitions and simulated transport callbacks.
//! Channel identity, deadlines and physical input are checked outside this API.
#![forbid(unsafe_code)]

use kestrel_core::signals::{
    Action::{Attack, Back, Forward, Jump, Left, Right, Use},
    ActionStream,
    Delivery::{Applied, Cancelled, Rejected},
};

#[test]
fn skipped_frames_cannot_be_reused_for_later_presses() {
    let mut stream = ActionStream::default();
    assert_eq!(stream.sample(20), None);
    stream.set_focused(true);
    stream.transition(Forward, true);
    assert_eq!(stream.sample(20), None);
    assert_eq!(stream.sample(21), Some(1));
    stream.transition(Right, true);
    assert_eq!(stream.sample(25), None);
    assert_eq!(stream.sample(22), None);
    assert_eq!(stream.deliver(21, 1), Cancelled);
    assert_eq!(stream.sample(25), None);
    assert_eq!(stream.sample(26), Some(9));
}

#[test]
fn same_mask_after_focus_change_requires_a_new_request() {
    let mut stream = ActionStream::default();
    stream.transition(Forward, true);
    stream.set_focused(true);
    assert_eq!(stream.sample(1), None);
    stream.transition(Forward, true);
    assert_eq!(stream.sample(2), Some(1));

    stream.set_focused(false);
    stream.transition(Left, true);
    stream.set_focused(true);
    stream.transition(Forward, true);
    assert_eq!(stream.sample(3), None);
    assert_eq!(stream.deliver(2, 3), Rejected);
    assert_eq!(stream.deliver(2, 1), Cancelled);
    assert_eq!(stream.visible(), 0);
    assert_eq!(stream.sample(2), None);
    assert_eq!(stream.sample(4), Some(1));
    assert_eq!(stream.deliver(2, 1), Rejected);
    assert_eq!(stream.visible(), 0);
    assert_eq!(stream.deliver(4, 1), Applied);
    assert_eq!(stream.visible(), 1);
    stream.set_focused(false);
    assert_eq!(stream.visible(), 0);
    stream.set_focused(true);
    assert_eq!(stream.sample(5), None);
}

#[test]
fn remap_discards_the_held_action_and_drains_the_old_reply_once() {
    let mut stream = ActionStream::default();
    stream.set_focused(true);
    stream.transition(Attack, true);
    assert_eq!(stream.sample(1), Some(32));
    assert_eq!(stream.deliver(1, 32), Applied);
    stream.transition(Jump, true);
    assert_eq!(stream.sample(2), Some(48));

    // The host closes the input context before changing Attack to Use.
    stream.set_focused(false);
    stream.transition(Attack, false);
    stream.transition(Use, true);
    assert_eq!(stream.visible(), 0);
    assert_eq!(stream.deliver(2, 48), Cancelled);
    assert_eq!(stream.deliver(2, 48), Rejected);
    stream.set_focused(true);
    stream.transition(Use, false);
    assert_eq!(stream.sample(3), None);
    stream.transition(Use, true);
    assert_eq!(stream.sample(4), Some(64));
    assert_eq!(stream.deliver(4, 48), Rejected);
    assert_eq!(stream.deliver(4, 64), Applied);
    assert_eq!(stream.visible(), 64);
}

#[test]
fn rapid_toggle_during_a_delayed_reply_preserves_only_continuous_holds() {
    let mut stream = ActionStream::default();
    stream.set_focused(true);
    stream.transition(Back, true);
    stream.transition(Right, true);
    assert_eq!(stream.sample(10), Some(12));
    assert_eq!(stream.deliver(10, 12), Applied);
    stream.transition(Jump, true);
    assert_eq!(stream.sample(11), Some(28));
    for frame in 12..20 {
        stream.transition(Right, false);
        stream.transition(Right, true);
        assert_eq!(stream.sample(frame), None);
        assert_eq!(stream.visible(), 4);
    }
    assert_eq!(stream.deliver(11, 28), Cancelled);
    assert_eq!(stream.visible(), 4);
    assert_eq!(stream.sample(20), Some(28));
    stream.transition(Right, true); // repeated press does not change the hold
    stream.set_focused(true);
    assert_eq!(stream.deliver(20, 28), Applied);
    assert_eq!(stream.deliver(20, 28), Rejected);
    assert_eq!(stream.visible(), 28);

    for action in [Back, Right, Jump] {
        stream.transition(action, false);
    }
    assert_eq!(stream.visible(), 0);
    assert_eq!(stream.sample(21), Some(0));
    assert_eq!(stream.deliver(20, 28), Rejected);
    assert_eq!(stream.deliver(21, 0), Applied);
    assert_eq!(stream.sample(22), None);
}

#[test]
fn every_wrong_mask_and_wrong_frame_leaves_the_pending_request_untouched() {
    let mut stream = ActionStream::default();
    stream.set_focused(true);
    stream.transition(Left, true);
    stream.transition(Attack, true);
    assert_eq!(stream.sample(0), Some(34));
    assert_eq!(stream.deliver(u64::MAX, 34), Rejected);
    for mask in 0..=u16::MAX {
        if mask != 34 {
            assert_eq!(stream.deliver(0, mask), Rejected);
            assert_eq!(stream.visible(), 0);
        }
    }
    assert_eq!(stream.deliver(0, 34), Applied);
    assert_eq!(stream.visible(), 34);
    assert_eq!(stream.deliver(0, 34), Rejected);
}

#[test]
fn missing_reply_never_frees_the_channel_or_replays_input_on_restart() {
    let mut old = ActionStream::default();
    old.set_focused(true);
    old.transition(Use, true);
    assert_eq!(old.sample(10), Some(64));
    assert_eq!(old.deliver(10, 64), Applied);
    old.transition(Left, true);
    assert_eq!(old.sample(11), Some(66));
    for frame in 12..100 {
        assert_eq!(old.sample(frame), None);
        assert_eq!(old.visible(), 64);
    }

    // A timeout retires the activation. A late callback belongs only to its
    // original channel, even if its replacement reuses the frame and mask.
    old.set_focused(false);
    assert_eq!(old.visible(), 0);
    let mut fresh = ActionStream::default();
    fresh.set_focused(true);
    assert_eq!(fresh.sample(10), None);
    fresh.transition(Use, true);
    fresh.transition(Left, true);
    assert_eq!(fresh.sample(11), Some(66));
    assert_eq!(old.deliver(11, 66), Cancelled);
    assert_eq!(fresh.visible(), 0);
    assert_eq!(fresh.deliver(11, 66), Applied);
    assert_eq!(fresh.visible(), 66);
    assert_eq!(old.visible(), 0);
}
