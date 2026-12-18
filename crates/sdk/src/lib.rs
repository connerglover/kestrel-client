// SPDX-License-Identifier: MIT OR Apache-2.0
#![no_std]
#![forbid(unsafe_code)]

//! Typed bindings for Kestrel guest ABI v1. Each guest receives one approved
//! field per call. The host checks the tag and value against the original
//! sample before updating the corresponding retained view.

/// Reserved tag zero. A rejected input must never produce a live reading.
pub const REJECTED: i32 = 0;

/// Rounded completed frames per second (`display.fps`). The host measures
/// intervals of at least 250 ms, so this can reveal changes in device load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameRate(u16);

impl FrameRate {
    /// Reject negative and oversized samples instead of truncating them.
    pub fn from_input(input: i32) -> Option<Self> {
        u16::try_from(input).ok().map(Self)
    }

    /// Bind the sample to the host's FPS text node. The host owns formatting.
    pub fn text(self) -> i32 {
        (1 << 16) | i32::from(self.0)
    }
}

/// Approved held actions (`display.actions`), restricted to the reviewed
/// first-party guest. Changes arrive at most once per presented frame and
/// can reveal movement patterns. Bits 0 through 6 represent forward, left,
/// back, right, jump, attack and use in that order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HeldActions(u8);

impl HeldActions {
    /// Reject samples with any unknown bit set.
    pub fn from_input(input: i32) -> Option<Self> {
        u8::try_from(input)
            .ok()
            .filter(|&mask| mask <= 0x7f)
            .map(Self)
    }

    /// Bind all seven indicators together, including released actions.
    pub fn indicators(self) -> i32 {
        (2 << 16) | i32::from(self.0)
    }
}
