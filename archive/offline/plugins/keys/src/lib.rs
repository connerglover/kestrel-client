// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(target_arch = "wasm32", no_std)]

use kestrel_sdk::{HeldActions, REJECTED};

/// Bind one focused logical action snapshot to the seven indicators.
// SAFETY: This standalone Wasm module owns the sole kestrel_v1 export.
// Its C ABI uses one i32 in and one i32 out, with no pointers.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn kestrel_v1(input: i32) -> i32 {
    HeldActions::from_input(input).map_or(REJECTED, HeldActions::indicators)
}

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

#[cfg(test)]
mod tests {
    use super::kestrel_v1;

    #[test]
    fn preserves_overlapping_actions_and_releases() {
        for mask in 0..=127 {
            assert_eq!(kestrel_v1(mask), 0x0002_0000 | mask);
        }
        assert_eq!(kestrel_v1(0), 0x0002_0000);
    }

    #[test]
    fn rejects_unknown_bits_instead_of_masking_them() {
        for bit in 7..32 {
            assert_eq!(kestrel_v1((1 << bit) | 1), 0);
        }
    }
}
