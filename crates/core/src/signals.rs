// SPDX-License-Identifier: GPL-3.0-only

//! Host-side display signals. No clock, device events or gameplay commands cross the guest ABI.

use std::time::Duration;

/// A completed-frame counter sampled against one monotonic clock.
#[derive(Default)]
pub struct FrameRate {
    baseline: Option<(Duration, u64)>,
    previous: Option<(Duration, u64)>,
}

impl FrameRate {
    pub const WINDOW: Duration = Duration::from_millis(250);

    /// Establish a baseline on the first observation. Report rounded FPS only
    /// after at least 250 ms, including the full elapsed time of any stalls.
    /// Call with actual completion counts, even when no frames completed.
    pub fn observe(&mut self, elapsed_since_start: Duration, completed_total: u64) -> Option<u16> {
        let now = (elapsed_since_start, completed_total);
        if let Some((time, count)) = self.previous
            && (elapsed_since_start < time || completed_total < count)
        {
            // A discontinuity inside the current window invalidates it too.
            self.reset();
            return None;
        }
        self.previous = Some(now);
        let (start, first) = *self.baseline.get_or_insert(now);
        let elapsed = elapsed_since_start - start;
        if elapsed < Self::WINDOW {
            return None;
        }

        self.baseline = Some(now);
        // Even the largest u64 counter delta and Duration fit this sum in u128.
        let frames = u128::from(completed_total - first);
        let nanos = elapsed.as_nanos();
        let rounded = (frames * 1_000_000_000 + nanos / 2) / nanos;
        u16::try_from(rounded).ok()
    }

    /// Start a fresh observation window after resume, device replacement or counter reset.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Bit positions for the reviewed display.actions v1 field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Action {
    Forward = 0,
    Left = 1,
    Back = 2,
    Right = 3,
    Jump = 4,
    Attack = 5,
    Use = 6,
}

/// One activation of the keystrokes display. The caller supplies only focused,
/// already mapped logical transitions, excluding text input and key repeats.
#[derive(Default)]
pub struct Actions {
    held: u16,
    visible: u16,
    last_sent: u16,
    last_frame: Option<u64>,
    pending: Option<u64>,
}

impl Actions {
    pub fn press(&mut self, action: Action) {
        self.set_held(self.held | (1 << action as u8));
    }

    pub fn release(&mut self, action: Action) {
        self.set_held(self.held & !(1 << action as u8));
    }

    fn set_held(&mut self, mask: u16) {
        if self.held != mask {
            self.held = mask;
            self.visible &= mask;
            // Even a return to the previous mask needs a fresh reply.
            self.pending = None;
        }
    }

    /// Clear immediately on focus loss, menu or text entry, remapping, timeout,
    /// revocation or disconnect. Require a fresh press before sending again.
    /// Keep the frame sequence monotonic for this activation.
    pub fn clear(&mut self) {
        *self = Self {
            last_frame: self.last_frame,
            ..Self::default()
        };
    }

    /// Sample once per presented frame. Associate the frame number with the
    /// request in trusted code. Only the returned mask goes to the guest.
    pub fn sample(&mut self, frame_number: u64) -> Option<u16> {
        if self.last_frame.is_some_and(|last| frame_number <= last) {
            return None;
        }
        self.last_frame = Some(frame_number);
        if self.pending.is_some() || (self.held == self.last_sent && self.visible == self.held) {
            return None;
        }
        self.pending = Some(frame_number);
        self.last_sent = self.held;
        Some(self.held)
    }

    /// After checking channel identity, activation and ABI tag, accept only the
    /// current request's exact mask once. A frame number is local to one activation.
    pub fn accept(&mut self, sampled_frame: u64, mask: u16) -> bool {
        if self.pending != Some(sampled_frame) || mask != self.held {
            return false;
        }
        self.pending = None;
        self.visible = mask;
        true
    }

    /// Trusted compositor state. Releases take effect without waiting on a guest.
    pub fn visible(&self) -> u16 {
        self.visible
    }
}

/// Trusted input context for a single display activation. A queued reply can
/// outlive a focus change. Drain that exact reply before reusing the channel,
/// even if the next focused press produces the same bit mask.
#[derive(Default)]
pub struct ActionStream {
    actions: Actions,
    focused: bool,
    in_flight: Option<(u64, u16)>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Delivery {
    Applied,
    Cancelled,
    Rejected,
}

impl ActionStream {
    /// Close on blur, menu entry, remap or lost input. Reopening alone cannot
    /// restore held keys. Only the trusted host supplies new logical events.
    pub fn set_focused(&mut self, focused: bool) {
        if !focused {
            self.actions.clear();
        }
        self.focused = focused;
    }

    pub fn transition(&mut self, action: Action, pressed: bool) {
        if self.focused {
            if pressed {
                self.actions.press(action);
            } else {
                self.actions.release(action);
            }
        }
    }

    pub fn visible(&self) -> u16 {
        self.actions.visible()
    }

    /// Only call when the transport is ready. A failed send or a timeout
    /// terminates this activation, never retry it on a different channel.
    pub fn sample(&mut self, frame: u64) -> Option<u16> {
        if !self.focused || self.in_flight.is_some() {
            // A frame skipped while draining or unfocused cannot later carry
            // a press that occurred after that frame.
            self.actions.last_frame = self.actions.last_frame.max(Some(frame));
            return None;
        }
        let mask = self.actions.sample(frame)?;
        self.in_flight = Some((frame, mask));
        Some(mask)
    }

    /// Only the session may report a revoked send. Never apply a display
    /// update on this path, even if an identical mask has become current.
    pub(crate) fn skipped(&mut self, frame: u64, mask: u16) -> Delivery {
        if self.in_flight != Some((frame, mask)) || self.actions.pending.is_some() {
            return Delivery::Rejected;
        }
        self.in_flight = None;
        Delivery::Cancelled
    }

    /// Use only after validating the worker identity, channel and deadline.
    pub fn deliver(&mut self, frame: u64, mask: u16) -> Delivery {
        if self.in_flight != Some((frame, mask)) {
            return Delivery::Rejected;
        }
        self.in_flight = None;
        if self.focused && self.actions.accept(frame, mask) {
            Delivery::Applied
        } else {
            Delivery::Cancelled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    #[test]
    fn samples_count_deltas_over_irregular_intervals_including_stalls() {
        let mut rate = FrameRate::default();
        let ms = Duration::from_millis;
        assert_eq!(rate.observe(ms(700), 531), None);
        assert_eq!(rate.observe(ms(900), 580), None);
        assert_eq!(rate.observe(ms(900), 580), None);
        assert_eq!(rate.observe(ms(1200), 591), Some(120));
        assert_eq!(rate.observe(ms(1200), 591), None);
        assert_eq!(rate.observe(ms(2000), 601), Some(13));
        assert_eq!(rate.observe(ms(3800), 601), Some(0));
        assert_eq!(rate.observe(ms(4101), 602), Some(3));
    }

    #[test]
    fn enforces_four_updates_per_second_even_under_heavy_polling() {
        let mut rate = FrameRate::default();
        let updates: Vec<_> = (0..=1000)
            .filter_map(|ms| {
                rate.observe(Duration::from_millis(ms), ms)
                    .map(|fps| (ms, fps))
            })
            .collect();
        assert_eq!(
            updates,
            [(250, 1000), (500, 1000), (750, 1000), (1000, 1000)]
        );
    }

    #[test]
    fn resets_and_discontinuities_cannot_join_unrelated_counters() {
        let mut rate = FrameRate::default();
        let ms = Duration::from_millis;
        assert_eq!(rate.observe(ms(0), 0), None);
        assert_eq!(rate.observe(ms(120), 20), None);
        assert_eq!(rate.observe(ms(250), 19), None);
        assert_eq!(rate.observe(ms(600), 40), None);
        assert_eq!(rate.observe(ms(710), 50), None);
        assert_eq!(rate.observe(ms(700), 51), None);
        assert_eq!(rate.observe(ms(960), 80), None);
        assert_eq!(rate.observe(ms(1210), 90), Some(40));
        rate.reset();
        assert_eq!(rate.observe(ms(3000), 100), None);
        assert_eq!(rate.observe(ms(3250), 110), Some(40));
    }

    #[test]
    fn out_of_range_samples_do_not_wrap_or_clip() {
        let mut rate = FrameRate::default();
        let sec = Duration::from_secs;
        assert_eq!(rate.observe(sec(0), 0), None);
        assert_eq!(rate.observe(sec(1), 65535), Some(u16::MAX));
        assert_eq!(rate.observe(sec(2), 131071), None);
        assert_eq!(rate.observe(sec(3), u64::MAX), None);
        rate.reset();
        assert_eq!(rate.observe(Duration::ZERO, 0), None);
        assert_eq!(rate.observe(Duration::MAX, u64::MAX), Some(1));
    }

    #[test]
    fn all_v1_bits_are_independent_and_repeats_are_inert() {
        for (index, action) in [Forward, Left, Back, Right, Jump, Attack, Use]
            .into_iter()
            .enumerate()
        {
            let mut keys = Actions::default();
            let bit = 1 << index;
            keys.press(action);
            assert_eq!(keys.sample(0), Some(bit));
            keys.press(action);
            assert_eq!(keys.sample(1), None);
            assert!(keys.accept(0, bit));
            assert_eq!(keys.visible(), bit);
            keys.release(action);
            keys.release(action);
            assert_eq!(keys.visible(), 0);
            assert_eq!(keys.sample(2), Some(0));
            assert!(keys.accept(2, 0));
            assert_eq!(keys.sample(3), None);
        }
    }

    #[test]
    fn coalesces_latest_mask_and_clears_released_bits_immediately() {
        let mut keys = Actions::default();
        assert_eq!(keys.sample(0), None);
        keys.press(Attack);
        keys.release(Attack);
        assert_eq!(keys.sample(1), None);
        keys.press(Forward);
        keys.press(Left);
        keys.press(Jump);
        assert_eq!(keys.sample(2), Some(19));
        assert_eq!(keys.visible(), 0);
        assert!(keys.accept(2, 19));
        keys.release(Left);
        assert_eq!(keys.visible(), 17);
        keys.press(Right);
        assert_eq!(keys.sample(2), None);
        assert_eq!(keys.sample(1), None);
        assert_eq!(keys.sample(3), Some(25));
        assert_eq!(keys.visible(), 17);
        assert!(keys.accept(3, 25));
        assert_eq!(keys.visible(), 25);
    }

    #[test]
    fn stale_or_duplicate_reply_cannot_restore_a_repeated_mask() {
        let mut keys = Actions::default();
        keys.press(Forward);
        assert_eq!(keys.sample(4), Some(1));
        keys.release(Forward);
        keys.press(Forward);
        assert!(!keys.accept(4, 1));
        assert_eq!(keys.sample(5), Some(1));
        assert!(!keys.accept(4, 1));
        assert!(!keys.accept(5, 0x81));
        assert_eq!(keys.visible(), 0);
        assert!(keys.accept(5, 1));
        assert!(!keys.accept(5, 1));
        keys.release(Forward);
        keys.press(Forward);
        assert_eq!(keys.visible(), 0);
        assert_eq!(keys.sample(6), Some(1));
        assert!(keys.accept(6, 1));
    }

    #[test]
    fn focus_and_binding_changes_invalidate_pending_work() {
        let mut keys = Actions::default();
        keys.press(Left);
        assert_eq!(keys.sample(1), Some(2));
        assert!(keys.accept(1, 2));
        keys.press(Forward);
        assert_eq!(keys.sample(2), Some(3));
        keys.clear();
        assert_eq!(keys.visible(), 0);
        assert_eq!(keys.sample(3), None);
        keys.press(Left);
        keys.press(Forward);
        assert_eq!(keys.sample(2), None);
        assert_eq!(keys.sample(4), Some(3));
        assert!(!keys.accept(2, 3));
        assert!(keys.accept(4, 3));
        keys.clear();
        keys.press(Right);
        assert_eq!(keys.sample(5), Some(8));
        assert_eq!(keys.visible(), 0);
    }
}
