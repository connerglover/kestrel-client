// SPDX-License-Identifier: GPL-3.0-only
//! Windows limits for one short-lived, trusted diagnostic worker. This
//! irreversible operation belongs in the child, never in the supervisor.
#![cfg(windows)]
#![deny(unsafe_op_in_unsafe_fn)]

mod cpu;
mod launch;
pub use launch::{Process, spawn_worker};

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_LIMIT_PROCESS_TIME,
    JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::{BOOL, PCWSTR};

const MEMORY: usize = 64 * 1024 * 1024;
const USER_TIME: i64 = 10_000_000; // one second, in Windows 100 ns units
const SIZE: u32 = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;

/// Actual kernel readback for private diagnostics only.
pub struct Limits {
    pub flags: u32,
    pub memory: usize,
    pub user_time: i64,
}

/// Failure is terminal, even if assignment already succeeded. No guest
/// data may be received before this returns successfully.
pub fn restrict_current_worker() -> std::io::Result<Limits> {
    let flags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_PROCESS_TIME;
    let requested = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: flags,
            ActiveProcessLimit: 1,
            PerProcessUserTimeLimit: USER_TIME,
            ..Default::default()
        },
        ProcessMemoryLimit: MEMORY,
        ..Default::default()
    };
    // SAFETY: null security attributes and name create a fresh non-inheritable
    // job. On success we exclusively own the returned CloseHandle resource.
    let owner = unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        OwnedHandle::from_raw_handle(job.0)
    };
    let job = HANDLE(owner.as_raw_handle());
    let mut actual = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let mut length = 0;
    let mut member = BOOL::default();
    // SAFETY: owner lives through every call. The current process pseudo-handle
    // is borrowed and never closed. Both buffers are the exact repr(C) type and
    // size for this information class. All output pointers are exclusive, live
    // locals. These synchronous system calls do not retain the buffers.
    unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const requested).cast(),
            SIZE,
        )?;
        let process = GetCurrentProcess();
        AssignProcessToJobObject(job, process)?;
        IsProcessInJob(process, Some(job), &mut member)?;
        QueryInformationJobObject(
            Some(job),
            JobObjectExtendedLimitInformation,
            (&raw mut actual).cast(),
            SIZE,
            Some(&mut length),
        )?;
    }
    let basic = actual.BasicLimitInformation;
    if !member.as_bool()
        || length != SIZE
        || basic.LimitFlags != flags
        || basic.ActiveProcessLimit != 1
        || actual.ProcessMemoryLimit != MEMORY
        || basic.PerProcessUserTimeLimit != USER_TIME
    {
        return Err(std::io::Error::other("worker limits unavailable"));
    }
    // No kill-on-close or breakaway. Membership lasts until process exit,
    // without retaining an open job handle during guest execution.
    Ok(Limits {
        flags: basic.LimitFlags.0,
        memory: actual.ProcessMemoryLimit,
        user_time: basic.PerProcessUserTimeLimit,
    })
}
