//! Reproduce the two tiny stripped Rust guest modules in tests, so the CLI
//! and Studio exercise the production pins without a separate Wasm toolchain.

pub fn fixture(index: usize) -> Vec<u8> {
    let (entry, mask) = [("fps", 65535), ("keys", 31)][index];
    wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 16 128)
            (global (mut i32) (i32.const 1048576))
            (func (export "kestrel_{entry}_v1") (param i32) (result i32)
                local.get 0 i32.const {mask} i32.and))"#
    ))
    .unwrap()
}
