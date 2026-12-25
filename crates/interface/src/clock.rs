//! What the clock on the wall says here.

pub struct Local {
    pub year: i32,
    /// From 1.
    pub month: i32,
    pub day: i32,
    /// From Sunday, which is 0.
    pub weekday: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

#[cfg(windows)]
pub fn local() -> Local {
    // SAFETY: Windows only fills in the time.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        t
    };
    Local {
        year: t.wYear.into(),
        month: t.wMonth.into(),
        day: t.wDay.into(),
        weekday: t.wDayOfWeek.into(),
        hour: t.wHour.into(),
        minute: t.wMinute.into(),
        second: t.wSecond.into(),
    }
}
#[cfg(unix)]
pub fn local() -> Local {
    // SAFETY: Both only write where they are told, and all zeros is a valid time.
    let t = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    };
    Local {
        year: t.tm_year + 1900,
        month: t.tm_mon + 1,
        day: t.tm_mday,
        weekday: t.tm_wday,
        hour: t.tm_hour,
        minute: t.tm_min,
        second: t.tm_sec,
    }
}

#[test]
fn the_time_here_is_a_real_one() {
    let t = local();
    assert!(t.year >= 2026 && (1..=12).contains(&t.month) && (1..=31).contains(&t.day));
    assert!((0..7).contains(&t.weekday) && (0..24).contains(&t.hour));
    assert!((0..60).contains(&t.minute) && (0..=60).contains(&t.second));
}
