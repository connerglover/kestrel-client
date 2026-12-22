//! The few OpenGL calls needed to pass pictures to and from the game's window.
#![allow(clippy::too_many_arguments)]
use std::ffi::{CStr, c_char, c_void};

#[link(name = "opengl32")]
unsafe extern "system" {
    fn wglGetProcAddress(name: *const c_char) -> *const c_void;
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glIsEnabled(what: u32) -> u8;
    fn glEnable(what: u32);
    fn glDisable(what: u32);
    fn glGenTextures(count: i32, out: *mut u32);
    fn glDeleteTextures(count: i32, names: *const u32);
    fn glBindTexture(kind: u32, name: u32);
    fn glFlush();
    fn glFinish();
    fn glGetError() -> u32;
}

const TEXTURE_2D: u32 = 0x0DE1;
const TEXTURE_BINDING: u32 = 0x8069;
const SCISSOR: u32 = 0x0C11;
const READ: u32 = 0x8CA8;
const DRAW: u32 = 0x8CA9;
const READ_BINDING: u32 = 0x8CAA;
const DRAW_BINDING: u32 = 0x8CA6;
const COLOR_0: u32 = 0x8CE0;
const COMPLETE: u32 = 0x8CD5;
const COLOR_BIT: u32 = 0x4000;
const NEAREST: u32 = 0x2600;
const RGBA8: u32 = 0x8058;
const DEDICATED: u32 = 0x9581;
const OPAQUE_WIN32: u32 = 0x9587;
const DEVICE_COUNT: u32 = 0x9596;
const DEVICE_UUID: u32 = 0x9597;
/// How a picture is arranged when it changes hands.
pub const TO_DRAW: u32 = 0x958E;
pub const TO_READ: u32 = 0x9591;

macro_rules! calls {
    ($($field:ident $name:literal ($($arg:ty),*) $(-> $out:ty)?;)*) => {
        pub struct Gl { $($field: unsafe extern "system" fn($($arg),*) $(-> $out)?,)* }
        impl Gl {
            /// Needs the game's OpenGL context on this thread.
            pub fn load() -> Result<Self, String> {
                Ok(Self { $($field: {
                    let p = find($name)?;
                    // SAFETY: the types are the ones the extension documents.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn($($arg),*) $(-> $out)?>(p) }
                },)* })
            }
        }
    };
}
fn find(name: &CStr) -> Result<*const c_void, String> {
    // SAFETY: a plain lookup by name.
    let p = unsafe { wglGetProcAddress(name.as_ptr()) };
    // Some drivers answer with small numbers when a call is missing.
    if (p as isize) > 3 || (p as isize) < -1 {
        return Ok(p);
    }
    Err(format!(
        "This graphics driver can't share pictures with Kestrel ({} is missing).",
        name.to_string_lossy()
    ))
}
calls! {
    gen_frames c"glGenFramebuffers" (i32, *mut u32);
    delete_frames c"glDeleteFramebuffers" (i32, *const u32);
    bind_frame c"glBindFramebuffer" (u32, u32);
    attach c"glFramebufferTexture2D" (u32, u32, u32, u32, i32);
    check c"glCheckFramebufferStatus" (u32) -> u32;
    blit c"glBlitFramebuffer" (i32, i32, i32, i32, i32, i32, i32, i32, u32, u32);
    unsigned_bytes c"glGetUnsignedBytei_vEXT" (u32, u32, *mut u8);
    create_memory c"glCreateMemoryObjectsEXT" (i32, *mut u32);
    delete_memory c"glDeleteMemoryObjectsEXT" (i32, *const u32);
    memory_setting c"glMemoryObjectParameterivEXT" (u32, u32, *const i32);
    import_memory c"glImportMemoryWin32HandleEXT" (u32, u64, u32, *mut c_void);
    storage c"glTexStorageMem2DEXT" (u32, i32, u32, i32, i32, u32, u64);
    gen_semaphores c"glGenSemaphoresEXT" (i32, *mut u32);
    import_semaphore c"glImportSemaphoreWin32HandleEXT" (u32, u32, *mut c_void);
    signal c"glSignalSemaphoreEXT" (u32, u32, *const u32, u32, *const u32, *const u32);
    wait c"glWaitSemaphoreEXT" (u32, u32, *const u32, u32, *const u32, *const u32);
}

/// A picture that lives in memory from the other graphics device.
pub struct Picture {
    memory: u32,
    texture: u32,
    frame: u32,
    size: [i32; 2],
}

fn get(name: u32) -> u32 {
    let mut n = 0;
    // SAFETY: these settings are single numbers.
    unsafe { glGetIntegerv(name, &mut n) };
    n as u32
}
fn check(what: &str) -> Result<(), String> {
    // SAFETY: no conditions.
    match unsafe { glGetError() } {
        0 => Ok(()),
        code => Err(format!("OpenGL could not {what} (error {code:#x}).")),
    }
}

impl Gl {
    /// Identity of the graphics cards behind the game's window.
    pub fn cards(&self) -> Vec<[u8; 16]> {
        let count = get(DEVICE_COUNT).min(8);
        (0..count)
            .map(|i| {
                let mut id = [0; 16];
                // SAFETY: the identity is always 16 bytes.
                unsafe { (self.unsigned_bytes)(DEVICE_UUID, i, id.as_mut_ptr()) };
                id
            })
            .collect()
    }
    /// Forget errors the game left behind, so they aren't blamed on us.
    pub fn forget_errors(&self) {
        // SAFETY: no conditions. Bounded because a lost context repeats forever.
        let _ = (0..32).any(|_| unsafe { glGetError() } == 0);
    }
    pub fn semaphore(&self, handle: *mut c_void) -> Result<u32, String> {
        let mut name = 0;
        // SAFETY: the handle was just exported for this.
        unsafe {
            (self.gen_semaphores)(1, &mut name);
            (self.import_semaphore)(name, OPAQUE_WIN32, handle);
        }
        check("share a signal")?;
        Ok(name)
    }
    pub fn picture(
        &self,
        handle: *mut c_void,
        bytes: u64,
        size: [u32; 2],
    ) -> Result<Picture, String> {
        let size = size.map(|n| n as i32);
        let (mut memory, mut texture, mut frame) = (0, 0, 0);
        let (bound, read) = (get(TEXTURE_BINDING), get(READ_BINDING));
        // SAFETY: the handle, byte count and size describe one exported picture.
        let status = unsafe {
            (self.create_memory)(1, &mut memory);
            (self.memory_setting)(memory, DEDICATED, &1);
            (self.import_memory)(memory, bytes, OPAQUE_WIN32, handle);
            glGenTextures(1, &mut texture);
            glBindTexture(TEXTURE_2D, texture);
            (self.storage)(TEXTURE_2D, 1, RGBA8, size[0], size[1], memory, 0);
            glBindTexture(TEXTURE_2D, bound);
            (self.gen_frames)(1, &mut frame);
            (self.bind_frame)(READ, frame);
            (self.attach)(READ, COLOR_0, TEXTURE_2D, texture, 0);
            let status = (self.check)(READ);
            (self.bind_frame)(READ, read);
            status
        };
        let picture = Picture {
            memory,
            texture,
            frame,
            size,
        };
        let result = check("share a picture");
        if result.is_err() || status != COMPLETE {
            self.delete(&picture);
            result?;
            return Err("OpenGL refused a shared picture.".into());
        }
        Ok(picture)
    }
    pub fn delete(&self, p: &Picture) {
        // SAFETY: only names made by `picture`.
        unsafe {
            (self.delete_frames)(1, &p.frame);
            glDeleteTextures(1, &p.texture);
            (self.delete_memory)(1, &p.memory);
        }
    }
    /// Copy between the game's current picture and a shared one. OpenGL counts
    /// rows from the bottom, so the copy is turned over.
    fn copy(&self, from: u32, to: u32, [w, h]: [i32; 2]) {
        let (read, draw) = (get(READ_BINDING), get(DRAW_BINDING));
        // SAFETY: both frames are at least this size, and everything is put back.
        unsafe {
            let scissor = glIsEnabled(SCISSOR) != 0;
            if scissor {
                glDisable(SCISSOR);
            }
            (self.bind_frame)(READ, from);
            (self.bind_frame)(DRAW, to);
            (self.blit)(0, 0, w, h, 0, h, w, 0, COLOR_BIT, NEAREST);
            (self.bind_frame)(READ, read);
            (self.bind_frame)(DRAW, draw);
            if scissor {
                glEnable(SCISSOR);
            }
        }
    }
    /// Copy what the game has drawn, and signal when it is ready.
    pub fn hand_over(&self, to: &Picture, ready: u32) {
        self.copy(get(DRAW_BINDING), to.frame, to.size);
        // SAFETY: one texture and one layout.
        unsafe {
            (self.signal)(ready, 0, std::ptr::null(), 1, &to.texture, &TO_READ);
            glFlush();
        }
    }
    /// Wait for the finished picture and put it where the game is drawing.
    pub fn take_back(&self, from: &Picture, done: u32) {
        // SAFETY: one texture and one layout.
        unsafe { (self.wait)(done, 0, std::ptr::null(), 1, &from.texture, &TO_DRAW) };
        self.copy(from.frame, get(DRAW_BINDING), from.size);
    }
    pub fn finish(&self) {
        // SAFETY: no conditions.
        unsafe { glFinish() };
    }
}
