//! Bindings for Kestrel plugins. See [live].
//! No allocator, system interface, ambient permissions or runtime dependencies.
#![no_std]

pub mod live;

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn trap(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
