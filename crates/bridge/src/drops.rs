//! What the game's window hears and Minecraft doesn't: files that someone drops on
//! it, and how far the mouse itself moved.
use std::path::PathBuf;

#[cfg(windows)]
pub use window::{moved, taken, watch};
#[cfg(not(windows))]
pub fn watch(_mouse: bool) {}
#[cfg(not(windows))]
pub fn moved() -> Option<[i32; 2]> {
    None
}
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
            atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::Relaxed},
        },
    };
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{Gdi::WindowFromDC, OpenGL::wglGetCurrentDC},
        UI::{
            Input::{
                GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, MOUSE_VIRTUAL_DESKTOP, RAWINPUT,
                RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_REMOVE, RIM_TYPEMOUSE,
                RegisterRawInputDevices,
            },
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW},
            WindowsAndMessaging::{
                CallWindowProcW, DefWindowProcW, GWLP_WNDPROC, SetWindowLongPtrW, WM_DROPFILES,
                WM_INPUT, WNDPROC,
            },
        },
    };

    /// The window that is watched, and what handled its messages before.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static BEFORE: AtomicIsize = AtomicIsize::new(0);
    static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    const MOST: u32 = 50;
    /// Whether the mouse says how far it moved, and how far that was.
    static RAW: AtomicBool = AtomicBool::new(false);
    /// Whether it last said a place instead of a distance.
    static PLACED: AtomicBool = AtomicBool::new(false);
    static MOVED: [AtomicI32; 2] = [const { AtomicI32::new(0) }; 2];

    /// The game makes a new window when it changes to fullscreen and back, so
    /// this runs with every frame. It has to run where the game draws, which is
    /// also where its window gets its messages.
    pub fn watch(mouse: bool) {
        // SAFETY: Both only look up handles that belong to this thread.
        let window = unsafe { WindowFromDC(wglGetCurrentDC()) };
        if window.is_null() {
            return;
        }
        let new = window as isize != WINDOW.load(Relaxed);
        if new {
            attach(window);
        }
        if mouse != RAW.load(Relaxed) || (new && mouse) {
            listen(window, mouse);
        }
    }
    /// Have the mouse itself say how far it moves, or stop that.
    fn listen(window: HWND, on: bool) {
        // The usual numbers for a mouse. It is only heard while the game is in front.
        let mouse = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { 0 } else { RIDEV_REMOVE },
            hwndTarget: if on { window } else { std::ptr::null_mut() },
        };
        // SAFETY: one complete description, with its size.
        let done =
            unsafe { RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) };
        RAW.store(on && done != 0, Relaxed);
    }
    /// How far the mouse moved right and down since the last call. `None` when
    /// it doesn't say.
    pub fn moved() -> Option<[i32; 2]> {
        let moved = [0, 1].map(|i| MOVED[i].swap(0, Relaxed));
        (RAW.load(Relaxed) && !PLACED.load(Relaxed)).then_some(moved)
    }
    fn hear(input: LPARAM) {
        let mut one = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: Windows passes this handle with the message, and writes at most
        // `size` bytes. A mouse's news always fit.
        let mouse = unsafe {
            let all = GetRawInputData(
                input as HRAWINPUT,
                RID_INPUT,
                (&raw mut one).cast(),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if all == u32::MAX || one.header.dwType != RIM_TYPEMOUSE {
                return;
            }
            one.data.mouse
        };
        // Tablets and remote desktops say where they are instead. The game knows that better.
        if mouse.usFlags & (MOUSE_MOVE_ABSOLUTE | MOUSE_VIRTUAL_DESKTOP) != 0 {
            PLACED.store(true, Relaxed);
            return;
        }
        PLACED.store(false, Relaxed);
        MOVED[0].fetch_add(mouse.lLastX, Relaxed);
        MOVED[1].fetch_add(mouse.lLastY, Relaxed);
    }
    fn attach(window: HWND) {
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
        if message == WM_INPUT {
            hear(long);
        }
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
    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
                SetForegroundWindow, WS_POPUP, WS_VISIBLE,
            },
        };

        #[test]
        #[ignore = "opens a window and moves the real mouse"]
        fn the_mouse_says_how_far_it_moved() {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let none = std::ptr::null_mut();
            let settle = || {
                for _ in 0..50 {
                    let mut m = MSG::default();
                    // SAFETY: the message is only read by Windows.
                    unsafe {
                        while PeekMessageW(&mut m, none, 0, 0, PM_REMOVE) != 0 {
                            DispatchMessageW(&m);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            };
            let push = |dx, dy| {
                let mi = MOUSEINPUT {
                    dx,
                    dy,
                    dwFlags: MOUSEEVENTF_MOVE,
                    ..Default::default()
                };
                let one = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 { mi },
                };
                // SAFETY: one complete input, with its size.
                assert_eq!(unsafe { SendInput(1, &one, size_of::<INPUT>() as i32) }, 1);
            };
            // SAFETY: a plain window of a class that always exists.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_POPUP | WS_VISIBLE,
                    0,
                    0,
                    300,
                    200,
                    none,
                    none,
                    none,
                    std::ptr::null(),
                )
            };
            assert!(!window.is_null());
            // SAFETY: the window is ours.
            unsafe { SetForegroundWindow(window) };
            attach(window);
            settle();
            push(3, 4);
            settle();
            assert_eq!(moved(), None);
            listen(window, true);
            // Windows doubles larger made-up steps, as pointer acceleration.
            push(5, -2);
            push(-2, 4);
            settle();
            assert_eq!(moved(), Some([3, 2]));
            assert_eq!(moved(), Some([0, 0]));
            listen(window, false);
            assert_eq!(moved(), None);
        }
    }
}
