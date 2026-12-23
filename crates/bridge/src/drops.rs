//! Files that someone drops on the game's window.
use std::path::PathBuf;

#[cfg(windows)]
pub use window::{taken, watch};
#[cfg(not(windows))]
pub fn watch() {}
#[cfg(not(windows))]
pub fn taken() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(windows)]
mod window {
    use super::PathBuf;
    use std::{
        ffi::{OsString, c_void},
        os::windows::ffi::OsStringExt,
        sync::{
            Mutex,
            atomic::{AtomicIsize, Ordering::Relaxed},
        },
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{Gdi::WindowFromDC, OpenGL::wglGetCurrentDC},
        UI::{
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW},
            WindowsAndMessaging::{
                CallWindowProcW, DefWindowProcW, GWLP_WNDPROC, SetWindowLongPtrW, WM_DROPFILES,
                WNDPROC,
            },
        },
    };

    /// The window that is watched, and what handled its messages before.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static BEFORE: AtomicIsize = AtomicIsize::new(0);
    static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    const MOST: u32 = 50;

    /// The game makes a new window when it changes to fullscreen and back, so
    /// this runs with every frame. It has to run where the game draws, which is
    /// also where its window gets its messages.
    pub fn watch() {
        // SAFETY: Both only look up handles that belong to this thread.
        let window = unsafe { WindowFromDC(wglGetCurrentDC()) };
        if window.is_null() || window as isize == WINDOW.load(Relaxed) {
            return;
        }
        // SAFETY: The window belongs to this thread, `receive` has the right
        // signature, and this library stays loaded as long as the game runs.
        unsafe {
            WINDOW.store(window as isize, Relaxed);
            let new = receive as *const c_void as isize;
            BEFORE.store(SetWindowLongPtrW(window, GWLP_WNDPROC, new), Relaxed);
            DragAcceptFiles(window, 1);
        }
    }
    pub fn taken() -> Vec<PathBuf> {
        DROPPED
            .try_lock()
            .map_or(Vec::new(), |mut all| std::mem::take(&mut *all))
    }

    unsafe extern "system" fn receive(
        window: HWND,
        message: u32,
        wide: WPARAM,
        long: LPARAM,
    ) -> LRESULT {
        if message == WM_DROPFILES {
            let drop = wide as *mut c_void;
            // SAFETY: Windows passes a list of files with this message, which
            // is ours until `DragFinish`.
            unsafe {
                let count = DragQueryFileW(drop, u32::MAX, std::ptr::null_mut(), 0);
                for i in 0..count.min(MOST) {
                    let size = DragQueryFileW(drop, i, std::ptr::null_mut(), 0);
                    let mut name = vec![0; size as usize + 1];
                    let size = DragQueryFileW(drop, i, name.as_mut_ptr(), size + 1);
                    let path = OsString::from_wide(&name[..size as usize]).into();
                    if let Ok(mut all) = DROPPED.lock() {
                        all.push(path);
                    }
                }
                DragFinish(drop);
            }
            return 0;
        }
        let before = BEFORE.load(Relaxed);
        // SAFETY: Windows gave this address for the window's earlier procedure.
        unsafe {
            if before == 0 {
                return DefWindowProcW(window, message, wide, long);
            }
            let before = std::mem::transmute::<isize, WNDPROC>(before);
            CallWindowProcW(before, window, message, wide, long)
        }
    }
}
