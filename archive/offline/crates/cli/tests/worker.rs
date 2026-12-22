// SPDX-License-Identifier: GPL-3.0-only

use std::io::{ErrorKind, Read, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

type Frame = [u8; 32];
const FPS: u8 = 1;
const ACTIONS: u8 = 2;
const GENERATION: u64 = 0x1234_5678_9abc_def0;
const CANARY: &str = "PRIVATE-test-837";
const ENV_CANARY: &str = "env-private-test-548";

// Encode independently of the production codec so a shared layout bug fails.
fn frame(op: u8, kind: u8, seq: u64, value: u16) -> Frame {
    let mut bytes = [0; 32];
    bytes[..4].copy_from_slice(b"KSW1");
    bytes[4] = op;
    bytes[5] = kind;
    bytes[6..8].copy_from_slice(&value.to_le_bytes());
    bytes[8..16].copy_from_slice(&GENERATION.to_le_bytes());
    bytes[16..24].copy_from_slice(&seq.to_le_bytes());
    bytes
}

// A bad message must terminate the worker, preserving exactly the responses
// to the accepted prefix. A clean EOF after that same prefix must succeed.
#[track_caller]
fn exchange(args: &[&str], input: &[u8], accepted: &[Frame], success: bool) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .env_clear()
        .env("KESTREL_TEST_SECRET", ENV_CANARY)
        .arg("__display-worker")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut writer = child.stdin.take().unwrap();
    let reader = child.stdout.take().unwrap();
    let errors = child.stderr.take().unwrap();
    let expected_len = accepted.len() * 32;
    // Drain both pipes while writing. The watchdog owns the process even if
    // the worker stops reading, and neither output can grow without bound.
    let (status, stdout, stderr) = thread::scope(|scope| {
        let output = scope.spawn(move || capture(reader, expected_len + 1));
        let diagnostics = scope.spawn(move || capture(errors, 4097));
        let send = scope.spawn(move || {
            // Coprime to 32, so the stream splits across every frame offset.
            input.chunks(17).try_for_each(|part| writer.write_all(part))
        });
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("display worker did not terminate");
            }
            thread::sleep(Duration::from_millis(5));
        };
        if let Err(error) = send.join().unwrap() {
            // Rejection of command-line arguments can precede the first write.
            assert!(!args.is_empty() && error.kind() == ErrorKind::BrokenPipe);
        }
        (status, output.join().unwrap(), diagnostics.join().unwrap())
    });
    assert!(stderr.len() <= 4096);
    for stream in [&stdout, &stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains(CANARY) && !text.contains(ENV_CANARY));
    }
    assert!(!String::from_utf8_lossy(&stderr).contains("panicked"));
    assert!(status.code().is_some());
    assert_eq!(status.success(), success);
    assert_eq!(stdout.len(), expected_len);
    for (request, &response) in accepted.iter().zip(stdout.as_chunks::<32>().0) {
        let mut expected = *request;
        expected[4] += 1; // Hello → Ready, Call → Reply
        if request[4] == 3 {
            let fuel = u32::from_le_bytes(response[24..28].try_into().unwrap());
            assert!((1..=50_000).contains(&fuel));
            expected[24..28].copy_from_slice(&fuel.to_le_bytes());
        }
        assert_eq!(response, expected);
    }
}

fn capture(pipe: impl Read, limit: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    pipe.take(limit as u64).read_to_end(&mut bytes).unwrap();
    bytes
}

#[test]
fn segmented_streams_never_repeat_the_last_reply_after_invalid_input() {
    for (kind, mask) in [(FPS, u16::MAX), (ACTIONS, 127)] {
        let mut requests = vec![frame(1, kind, 0, 0)];
        for seq in 1..=1024_u16 {
            let value = seq.wrapping_mul(257) & mask;
            requests.push(frame(3, kind, u64::from(seq), value));
        }
        let mut stream = requests.concat();
        exchange(&[], &stream, &requests, true);

        // After sustained valid traffic the next generation/sequence is
        // deliberately invalid. There must be no extra reply or echoed data.
        let mut invalid = frame(3, kind, 1025, 1);
        invalid[8..24].copy_from_slice(CANARY.as_bytes());
        stream.extend_from_slice(&invalid);
        exchange(&[], &stream, &requests, false);
    }
}

#[test]
fn both_builtins_answer_in_order_and_accept_clean_eof() {
    for (kind, max) in [(FPS, u16::MAX), (ACTIONS, 127)] {
        let requests = [
            frame(1, kind, 0, 0),
            frame(3, kind, 1, max),
            frame(3, kind, 2, 0),
            frame(3, kind, 3, 65),
        ];
        exchange(&[], &requests.concat(), &requests, true);
    }
    let hello = frame(1, FPS, 0, 0);
    exchange(&[], &hello, &[hello], true);
}

#[test]
fn requires_a_well_formed_hello_and_accepts_no_package() {
    let hello = frame(1, FPS, 0, 0);
    exchange(&[], &[], &[], false);
    exchange(&[], &hello[..31], &[], false);
    exchange(&[&format!("{CANARY}.kplugin")], &hello, &[], false);
    let mut package = [0; 32];
    package[..4].copy_from_slice(b"\0asm");
    package[4..4 + CANARY.len()].copy_from_slice(CANARY.as_bytes());
    exchange(&[], &package, &[], false);
    let mut no_generation = hello;
    no_generation[8..16].fill(0);
    for invalid in [
        no_generation,
        frame(1, 99, 0, 0),
        frame(1, FPS, 1, 0),
        frame(1, FPS, 0, 1),
        frame(2, FPS, 0, 0),
        frame(3, FPS, 1, 0),
    ] {
        exchange(&[], &invalid, &[], false);
    }
}

#[test]
fn handshake_binds_role_kind_generation_and_sequence() {
    let hello = frame(1, ACTIONS, 0, 0);
    let call = frame(3, ACTIONS, 1, 1);
    let mut stale = call;
    stale[15] ^= 1;
    for invalid in [
        hello,
        stale,
        frame(4, ACTIONS, 1, 1),
        frame(3, FPS, 1, 1),
        frame(3, ACTIONS, 0, 1),
        frame(3, ACTIONS, 2, 1),
        frame(3, ACTIONS, 1, 128),
    ] {
        exchange(&[], &[hello, invalid].concat(), &[hello], false);
    }
    exchange(&[], &[hello, call, call].concat(), &[hello, call], false);
}

#[test]
fn rejects_truncation_bad_magic_injected_fuel_and_reserved_bits() {
    let hello = frame(1, FPS, 0, 0);
    let call = frame(3, FPS, 1, 0x1234);
    let stream = [hello, call].concat();
    for length in [33, 63] {
        exchange(&[], &stream[..length], &[hello], false);
    }
    for offset in [3, 24, 31] {
        let mut invalid = call;
        invalid[offset] ^= 1;
        exchange(&[], &[hello, invalid].concat(), &[hello], false);
    }
}
