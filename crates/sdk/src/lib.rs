//! Bindings for Kestrel plugins. [live] is for the client. The two macros below are
//! the minimal v1 bindings for import-free, display-only Kestrel plugins.
//! No allocator, system interface, ambient permissions or runtime dependencies.
#![no_std]

pub mod live;

/// Declare one FPS text display. The host owns the label, styling and placement.
#[macro_export]
macro_rules! fps {
    ($format:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn kestrel_fps_v1(sample: i32) -> i32 {
            let format: fn(u16) -> u16 = $format;
            format(sample as u16) as i32
        }
    };
}

/// Declare the logical action display. No key codes or text are provided.
#[macro_export]
macro_rules! keystrokes {
    ($visible:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn kestrel_keys_v1(sample: i32) -> i32 {
            let visible: fn(u8) -> u8 = $visible;
            (visible(sample as u8) & 31) as i32
        }
    };
}

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn trap(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
