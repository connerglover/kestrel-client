// SPDX-License-Identifier: GPL-3.0-only
//! Standalone fixture so the real launcher can invoke its fixed worker entry.
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "__display-worker")
    {
        return if fixture::worker().is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    match fixture::parent() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("Worker launch test failed: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod fixture {
    use std::{
        env,
        io::{self, IsTerminal, Read, Write},
        os::windows::io::AsRawHandle,
        path::Path,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FILE_TYPE_CHAR, FILE_TYPE_PIPE, GetFileType},
    };

    const TIMEOUT: Duration = Duration::from_secs(5);

    pub fn worker() -> io::Result<()> {
        let exe = env::current_exe()?;
        if !env::args_os().eq(["kestrel.exe", "__display-worker"])
            || env::vars_os().next().is_some()
            || exe.parent() != Some(env::current_dir()?.as_path())
        {
            return Err(io::Error::other("unexpected worker context"));
        }
        let (input, output, mut errors) = (io::stdin(), io::stdout(), io::stderr());
        // SAFETY: all three standard streams live across these synchronous
        // type queries. The API neither consumes nor retains their handles.
        let types = unsafe {
            (
                GetFileType(HANDLE(input.as_raw_handle())),
                GetFileType(HANDLE(output.as_raw_handle())),
                GetFileType(HANDLE(errors.as_raw_handle())),
            )
        };
        if types != (FILE_TYPE_PIPE, FILE_TYPE_PIPE, FILE_TYPE_CHAR) || errors.is_terminal() {
            return Err(io::Error::other("unexpected standard handles"));
        }
        errors.write_all(b"discarded fixture message")?;
        let mut output = output.lock();
        output.write_all(b"R")?;
        output.flush()?;

        // A complete request requires the parent to close its writer. An
        // inherited copy of that writer would keep this read blocked.
        let mut request = Vec::new();
        input.lock().take(2).read_to_end(&mut request)?;
        if request != b"?" {
            return Err(io::Error::other("invalid fixture request"));
        }
        output.write_all(b"!")?;
        output.flush()
    }

    pub fn parent() -> Result<(), &'static str> {
        let exe = env::current_exe().map_err(|_| "fixture executable")?;
        let cwd = env::current_dir().map_err(|_| "fixture directory")?;
        // Cargo supplies a populated environment and a different cwd. Reject
        // a vacuous control, including a child missing its fixed argument.
        if env::vars_os().next().is_none() || exe.parent() == Some(cwd.as_path()) {
            return Err("parent context must differ from worker context");
        }
        exercise(&exe, false)?;
        exercise(&exe, true)
    }

    fn exercise(exe: &Path, terminate: bool) -> Result<(), &'static str> {
        let (mut child, mut input, mut output) =
            kestrel_worker_limits::spawn_worker(exe).map_err(|_| "spawn")?;
        let result = (|| {
            // Bound the wait for both the startup handshake and final EOF.
            let (tx, rx) = mpsc::channel();
            let reader = thread::spawn(move || {
                let mut ready = [0];
                if output.read_exact(&mut ready).is_err() || ready != *b"R" {
                    return;
                }
                if tx.send(()).is_err() {
                    return;
                }
                let expected: &[u8] = if terminate { b"" } else { b"!" };
                let mut reply = Vec::new();
                if output.take(2).read_to_end(&mut reply).is_ok() && reply == expected {
                    let _ = tx.send(());
                }
            });
            rx.recv_timeout(TIMEOUT)
                .map_err(|_| "worker context or readiness")?;
            if child.try_wait().map_err(|_| "poll live worker")?.is_some() {
                return Err("worker exited before request");
            }
            let before = child.cpu_time().map_err(|_| "initial CPU time")?;
            if terminate {
                // Keep stdin open until termination so EOF cannot cause exit.
                child.kill().map_err(|_| "terminate blocked worker")?;
            } else {
                input.write_all(b"?").map_err(|_| "send request")?;
                drop(input);
            }
            rx.recv_timeout(TIMEOUT).map_err(|_| "reply or EOF")?;
            reader.join().map_err(|_| "reader thread")?;
            let deadline = Instant::now() + TIMEOUT;
            let status = loop {
                if let Some(status) = child.try_wait().map_err(|_| "poll exit")? {
                    break status;
                }
                if Instant::now() >= deadline {
                    return Err("worker exit timeout");
                }
                thread::sleep(Duration::from_millis(2));
            };
            if status.code() != Some(if terminate { 1 } else { 0 })
                || child.try_wait().map_err(|_| "repeat exit poll")? != Some(status)
                || child.cpu_time().map_err(|_| "final CPU time")? < before
            {
                return Err("inconsistent worker exit or CPU time");
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = child.kill();
        }
        result
    }
}
