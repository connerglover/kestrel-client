// SPDX-License-Identifier: GPL-3.0-only
#![cfg(windows)]

use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[track_caller]
fn reject_handshake(report: bool, input: &[u8]) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kestrel"));
    command.env_clear().arg("__display-worker");
    if report {
        command.arg("--limits");
    }
    let mut child = command
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    thread::scope(|scope| {
        let exchange = scope.spawn(move || {
            if report {
                // Keep stdin open and untouched until the PID-bound report,
                // including the exact LF terminator, arrives in full.
                let expected =
                    format!("Kestrel limits v1 pid={pid} flags=266 memory=67108864 cpu=10000000\n");
                let mut bytes = vec![0; expected.len()];
                stdout.read_exact(&mut bytes).unwrap();
                assert_eq!(bytes, expected.as_bytes());
            }
            stdin.write_all(input).unwrap();
            drop(stdin);
            assert_eq!(
                stdout.read(&mut [0]).unwrap(),
                0,
                "unexpected worker output"
            );
        });
        let diagnostics = scope.spawn(move || {
            let mut bytes = Vec::new();
            stderr.take(257).read_to_end(&mut bytes).unwrap();
            bytes
        });
        // The process owner remains available even if the peer waits for
        // input before publishing the report or never acknowledges EOF.
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("worker limits exchange timed out");
            }
            thread::sleep(Duration::from_millis(5));
        };
        exchange.join().unwrap();
        let errors = diagnostics.join().unwrap();
        assert!(errors.is_empty() || errors == b"Kestrel: display worker failed\n");
        assert_eq!(status.code(), Some(1));
    });
}

#[test]
fn reports_exact_limits_before_malformed_hello_or_eof() {
    reject_handshake(true, &[0xa5; 32]);
    reject_handshake(true, &[]);
}

#[test]
fn ordinary_worker_never_reports_limits_on_bad_input() {
    reject_handshake(false, &[0xa5; 32]);
}
