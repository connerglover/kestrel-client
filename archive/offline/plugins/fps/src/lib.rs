// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(target_arch = "wasm32", no_std)]

use kestrel_sdk::{FrameRate, REJECTED};

/// Bind one completed-frame throughput sample to the FPS text node.
// SAFETY: This standalone Wasm module owns the sole kestrel_v1 export.
// Its C ABI uses one i32 in and one i32 out, with no pointers.
#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]
pub extern "C" fn kestrel_v1(input: i32) -> i32 {
    FrameRate::from_input(input).map_or(REJECTED, FrameRate::text)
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
    fn binds_all_valid_rates_including_zero() {
        for fps in 0..=65_535 {
            assert_eq!(kestrel_v1(fps), 0x0001_0000 | fps);
        }
    }

    #[test]
    fn rejects_invalid_rates_without_wrapping() {
        for fps in [i32::MIN, -1, 65_536, i32::MAX] {
            assert_eq!(kestrel_v1(fps), 0);
        }
    }
}
