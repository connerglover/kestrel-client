// SPDX-License-Identifier: GPL-3.0-only
//! Launch the pinned worker executable with exactly three inherited handles.
//! Neither paths nor command-line fragments come from a guest.

use crate::cpu::process_cpu;
use std::{
    fs::OpenOptions,
    io::{self, PipeReader, PipeWriter},
    os::windows::{
        ffi::OsStrExt,
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::Path,
    process::ExitStatus,
    time::Duration,
};
use windows::Win32::{
    Foundation::{
        DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_INSUFFICIENT_BUFFER, HANDLE, WAIT_OBJECT_0,
        WAIT_TIMEOUT,
    },
    System::Threading::{
        CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
        GetExitCodeProcess, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
        STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute,
        WaitForSingleObject,
    },
};
use windows::core::{PCWSTR, PWSTR};

/// The original process handle, retained independently of PID reuse.
pub struct Process(OwnedHandle);

impl Process {
    pub fn cpu_time(&self) -> io::Result<Duration> {
        process_cpu(self.0.as_handle())
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let handle = HANDLE(self.0.as_raw_handle());
        // SAFETY: self owns the live process handle throughout the wait
        // and query. Only a signalled process has a final exit code.
        unsafe {
            match WaitForSingleObject(handle, 0) {
                WAIT_TIMEOUT => Ok(None),
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    GetExitCodeProcess(handle, &mut code)?;
                    Ok(Some(ExitStatus::from_raw(code)))
                }
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    pub fn kill(&mut self) -> io::Result<()> {
        // SAFETY: this is the handle returned by our own CreateProcessW call.
        unsafe { TerminateProcess(HANDLE(self.0.as_raw_handle()), 1)? };
        Ok(())
    }
}

fn inherit(source: &impl AsHandle) -> io::Result<OwnedHandle> {
    let mut copy = HANDLE::default();
    // SAFETY: both pseudo-handles name this process. The source remains
    // borrowed during duplication. Only the new real handle is owned here.
    unsafe {
        let current = GetCurrentProcess();
        DuplicateHandle(
            current,
            HANDLE(source.as_handle().as_raw_handle()),
            current,
            &mut copy,
            0,
            true,
            DUPLICATE_SAME_ACCESS,
        )?;
        Ok(OwnedHandle::from_raw_handle(copy.0))
    }
}

fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut value: Vec<_> = path.as_os_str().encode_wide().collect();
    if !path.is_absolute() || value.contains(&0) || value.contains(&u16::from(b'"')) {
        return Err(io::Error::other("invalid worker path"));
    }
    value.push(0);
    Ok(value)
}

/// Supply the trusted CLI's absolute executable path. The caller owns
/// shutdown, including killing and reaping the worker on a failed handshake.
pub fn spawn_worker(exe: &Path) -> io::Result<(Process, PipeWriter, PipeReader)> {
    let application = wide(exe)?;
    let directory = wide(
        exe.parent()
            .ok_or_else(|| io::Error::other("no worker directory"))?,
    )?;
    let mut command: Vec<_> = "kestrel.exe __display-worker\0".encode_utf16().collect();
    let environment = [0_u16; 2];
    let (input, writer) = io::pipe()?;
    let (reader, output) = io::pipe()?;
    let null = OpenOptions::new().write(true).open(r"\\.\NUL")?;
    let mut bytes = 0;
    // SAFETY: the documented sizing call supplies only a writable size.
    let sizing = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut bytes) };
    if !matches!(sizing, Err(e) if e.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult())
        || bytes == 0
        || bytes > 65_536
    {
        return Err(io::Error::other("invalid worker attribute size"));
    }
    let mut storage = vec![0_u128; bytes.div_ceil(size_of::<u128>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
    let owners = [inherit(&input)?, inherit(&output)?, inherit(&null)?];
    let handles = owners.each_ref().map(|owner| HANDLE(owner.as_raw_handle()));
    let mut info = PROCESS_INFORMATION::default();
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: handles[0],
            hStdOutput: handles[1],
            hStdError: handles[2],
            ..Default::default()
        },
        lpAttributeList: list,
    };

    struct Cleanup(LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            // SAFETY: installed only on successful initialization, before
            // the backing allocation, attribute array or owners are dropped.
            unsafe { DeleteProcThreadAttributeList(self.0) };
        }
    }

    // SAFETY: the aligned allocation covers the queried size. Attribute
    // values and handles remain live and stationary through list deletion.
    // The three duplicates are real inheritable handles. Only their list is
    // inherited. All UTF-16 paths are terminated, the command is writable,
    // and the empty Unicode environment is double-NUL terminated. The first
    // field of repr(C) STARTUPINFOEXW is the required STARTUPINFOW prefix.
    let process = unsafe {
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut bytes)?;
        let _cleanup = Cleanup(list);
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(handles.as_ptr().cast()),
            size_of_val(&handles),
            None,
            None,
        )?;
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            Some(environment.as_ptr().cast()),
            PCWSTR(directory.as_ptr()),
            &startup.StartupInfo,
            &mut info,
        )?;
        // Success transfers two new handles. Discard the thread handle and
        // retain only the process. The child ends of our pipes close on return.
        drop(OwnedHandle::from_raw_handle(info.hThread.0));
        Process(OwnedHandle::from_raw_handle(info.hProcess.0))
    };
    Ok((process, writer, reader))
}
