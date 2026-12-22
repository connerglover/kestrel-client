// SPDX-License-Identifier: GPL-3.0-only
//! Keep the inheritable handle in a dedicated, single-test executable.
#![cfg(windows)]

use kestrel_worker_limits::{Process, spawn_worker};
use std::{
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    path::Path,
    process::ExitStatus,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::{
    GetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
};

const LIMIT: Duration = Duration::from_secs(5);

// The test thread retains the process even when a protocol read blocks.
struct Peer(Process);

impl Peer {
    fn wait(&mut self) -> io::Result<ExitStatus> {
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Some(status) = self.0.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "worker exit"));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.wait();
        }
    }
}

fn bounded<T: Send + 'static>(
    limit: Duration,
    operation: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let task = thread::spawn(operation);
    let deadline = Instant::now() + limit;
    while !task.is_finished() {
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "pipe operation"));
        }
        thread::sleep(Duration::from_millis(2));
    }
    task.join().unwrap()
}

#[test]
fn worker_excludes_unrelated_inheritable_writer_while_serving_calls() -> io::Result<()> {
    let (mut sentinel, writer) = io::pipe()?;
    let handle = HANDLE(writer.as_raw_handle());
    let mut flags = 0_u32;
    // SAFETY: writer owns this private pipe handle throughout both synchronous
    // calls. Only its inheritance bit changes. The output DWORD is exclusive.
    unsafe {
        SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        GetHandleInformation(handle, &mut flags)?;
    }
    assert_ne!(flags & HANDLE_FLAG_INHERIT.0, 0);

    let (child, mut input, mut output) = spawn_worker(Path::new(env!("CARGO_BIN_EXE_kestrel")))?;
    let mut peer = Peer(child);
    // An independent KSW1 hello for the FPS role, generation 13.
    let mut hello = [0_u8; 32];
    hello[..6].copy_from_slice(b"KSW1\x01\x01");
    hello[8] = 13;
    let (mut input, mut output, ready) = bounded(LIMIT, move || {
        input.write_all(&hello)?;
        let mut ready = [0; 32];
        output.read_exact(&mut ready)?;
        Ok((input, output, ready))
    })?;
    hello[4] = 2;
    assert_eq!(ready, hello);
    assert!(peer.0.try_wait()?.is_none());

    // Keep worker stdin open throughout. If the worker retained a copy, EOF
    // cannot arrive until the child exits, so a shutdown-only test would miss it.
    drop(writer);
    let eof = bounded(Duration::from_secs(1), move || sentinel.read(&mut [0]))
        .expect("unrelated writer still held after worker handshake");
    assert_eq!(eof, 0);
    assert!(peer.0.try_wait()?.is_none());

    let mut call = hello;
    call[4] = 3;
    call[6] = 144;
    call[16] = 1;
    let mut reply = bounded(LIMIT, move || {
        input.write_all(&call)?;
        let mut reply = [0; 32];
        output.read_exact(&mut reply)?;
        drop(input);
        assert_eq!(output.read(&mut [0])?, 0);
        Ok(reply)
    })?;
    let fuel = u32::from_le_bytes(reply[24..28].try_into().unwrap());
    assert!((1..=50_000).contains(&fuel));
    reply[24..28].fill(0);
    call[4] = 4;
    assert_eq!(reply, call);
    assert!(peer.wait()?.success());
    Ok(())
}
