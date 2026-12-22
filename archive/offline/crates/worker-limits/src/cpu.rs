// SPDX-License-Identifier: GPL-3.0-only
use std::{
    io,
    os::windows::io::{AsRawHandle, BorrowedHandle},
    time::Duration,
};
use windows::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::Threading::GetProcessTimes,
};

/// Cumulative kernel and user CPU across every thread in the worker.
pub(crate) fn process_cpu(process: BorrowedHandle<'_>) -> io::Result<Duration> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the caller lends a live handle for this synchronous query.
    // All four outputs are distinct writable FILETIMEs. Ignore the exit
    // timestamp, which is unspecified while the process is running.
    unsafe {
        GetProcessTimes(
            HANDLE(process.as_raw_handle()),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )?;
    }
    total_cpu(kernel, user)
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn total_cpu(kernel: FILETIME, user: FILETIME) -> io::Result<Duration> {
    // Each tick is 100 ns. Scale in Duration to preserve the full u64 range.
    ticks(kernel)
        .checked_add(ticks(user))
        .and_then(|count| Duration::from_nanos(count).checked_mul(100))
        .ok_or_else(|| io::Error::other("worker CPU time overflow"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::{AsHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    fn time(high: u32, low: u32) -> FILETIME {
        FILETIME {
            dwHighDateTime: high,
            dwLowDateTime: low,
        }
    }

    #[test]
    fn combines_kernel_and_user_across_word_and_second_boundaries() {
        assert_eq!(total_cpu(time(0, 0), time(0, 0)).unwrap(), Duration::ZERO);
        assert_eq!(
            total_cpu(time(0, 9_999_999), time(0, 2)).unwrap(),
            Duration::new(1, 100)
        );
        assert_eq!(
            total_cpu(time(1, u32::MAX), time(2, 1)).unwrap().as_nanos(),
            (4_u128 << 32) * 100
        );
    }

    #[test]
    fn preserves_maximum_tick_count_and_rejects_overflow() {
        let max = time(u32::MAX, u32::MAX);
        assert_eq!(
            total_cpu(max, time(0, 0)).unwrap().as_nanos(),
            u128::from(u64::MAX) * 100
        );
        assert!(total_cpu(max, time(0, 1)).is_err());
    }

    #[test]
    fn queries_the_same_live_process_twice_without_consuming_its_handle() -> io::Result<()> {
        // SAFETY: request a non-inheritable query handle to this test process.
        // On success ownership transfers exactly once to OwnedHandle.
        let process = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, std::process::id())?;
            OwnedHandle::from_raw_handle(handle.0)
        };
        let before = process_cpu(process.as_handle())?;
        assert!(process_cpu(process.as_handle())? >= before);
        Ok(())
    }
}
