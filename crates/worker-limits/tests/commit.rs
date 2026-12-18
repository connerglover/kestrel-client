// SPDX-License-Identifier: GPL-3.0-only
#![cfg(windows)]
#![forbid(unsafe_code)]

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

// A fresh test process for each observation. In particular do not reuse an
// allocation made before job assignment. No user-selected workload or path.
#[test]
fn process_commit_limit_survives_handle_close() {
    const FLAG: &str = "KESTREL_COMMIT_FIXTURE";
    const MIB: usize = 1024 * 1024;
    if let Some(mode) = std::env::var_os(FLAG) {
        let restricted = mode == "job";
        assert!(restricted || mode == "control");
        if restricted {
            let limits = kestrel_worker_limits::restrict_current_worker().unwrap();
            assert_eq!(limits.memory, 64 * MIB);
        }
        // Reserve, without filling, a single allocation larger than the
        // entire job allowance. Allocation failure must leave the child usable.
        let mut bytes = Vec::<u8>::new();
        let result = bytes.try_reserve_exact(std::hint::black_box(65 * MIB));
        assert_eq!(result.is_err(), restricted);
        drop(bytes);
        let mut small = Vec::<u8>::new();
        small.try_reserve_exact(4096).unwrap();
        assert!(small.capacity() >= 4096);
        println!("commit fixture finished");
        return;
    }
    for mode in ["control", "job"] {
        let output = Command::new(std::env::current_exe().unwrap())
            .creation_flags(0x08000000)
            .env_clear()
            .env(FLAG, mode)
            .args([
                "--exact",
                "process_commit_limit_survives_handle_close",
                "--nocapture",
            ])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(output.status.success(), "{mode}: {output:?}");
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("commit fixture finished")
        );
    }
}
