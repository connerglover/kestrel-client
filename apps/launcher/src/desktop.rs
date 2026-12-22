//! A picture of what is behind the window, for themes made of glass.
//!
//! It is taken when the window appears, is picked up or gets the keyboard. It
//! stays in memory, is replaced by the next one and is never saved or sent.
use kestrel_interface::theme::Picture;
use winit::window::Window;

pub struct Shot {
    /// Position on the desktop in physical pixels.
    pub at: [i32; 2],
    pub picture: Picture,
}

#[cfg(windows)]
pub fn look(window: &Window) -> Option<Shot> {
    use windows_sys::Win32::{
        Graphics::{Dwm::DwmFlush, Gdi::*},
        UI::WindowsAndMessaging::*,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let own = handle.hwnd.get() as *mut std::ffi::c_void;
    // SAFETY: The window outlives this call, every GDI object is released
    // below and the buffer has the size that its header describes.
    unsafe {
        let [x, y, w, h] = [
            SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
            SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN,
        ]
        .map(|m| GetSystemMetrics(m));
        if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
            return None;
        }
        // Leave this window out while the picture is taken.
        let hide = IsWindowVisible(own) != 0;
        if hide {
            if SetWindowDisplayAffinity(own, WDA_EXCLUDEFROMCAPTURE) == 0 {
                return None;
            }
            DwmFlush();
            DwmFlush();
        }
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let mut rgba = Vec::new();
        if !bitmap.is_null() && !bits.is_null() {
            let old = SelectObject(memory, bitmap);
            if BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY) != 0 {
                GdiFlush();
                let size = w as usize * h as usize * 4;
                rgba = std::slice::from_raw_parts(bits.cast::<u8>(), size).to_vec();
            }
            SelectObject(memory, old);
            DeleteObject(bitmap);
        }
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        if hide {
            SetWindowDisplayAffinity(own, WDA_NONE);
        }
        for p in rgba.as_chunks_mut::<4>().0 {
            *p = [p[2], p[1], p[0], 255];
        }
        (!rgba.is_empty()).then_some(Shot {
            at: [x, y],
            picture: Picture {
                width: w as u32,
                height: h as u32,
                rgba,
            },
        })
    }
}
#[cfg(not(windows))]
pub fn look(_: &Window) -> Option<Shot> {
    None
}
