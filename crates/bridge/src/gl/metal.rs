//! What Metal shares: surfaces that belong to the system. Apple's OpenGL stopped at
//! version 2.1 and only takes them as textures that count in pixels.
use super::*;
use objc2_core_foundation::CFRetained;
use objc2_io_surface::IOSurfaceRef;

/// How shaders start, and how they read a shared picture.
macro_rules! head {
    () => {
        "#version 120
#extension GL_EXT_gpu_shader4 : require
#extension GL_ARB_texture_rectangle : require
#define textureSize textureSize2D
#define SHARED sampler2DRect
#define look(s) texture2DRect(s, at * size)
"
    };
}
pub(super) use head;
pub const SHARED: u32 = 0x84F5;
pub const SHARED_BINDING: u32 = 0x84F6;

pub type Handle = CFRetained<IOSurfaceRef>;
/// The surface, and which kind of numbers is in it.
pub struct Memory(Handle, u32);
/// Both sides take turns without signals.
pub struct Signals;
impl Signals {
    pub fn load() -> Option<Self> {
        None
    }
}

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(
        context: *mut c_void,
        kind: u32,
        inside: u32,
        w: i32,
        h: i32,
        format: u32,
        numbers: u32,
        surface: &IOSurfaceRef,
        plane: u32,
    ) -> i32;
}

/// Give the bound texture what is in the surface by now.
fn show(Memory(surface, inside): &Memory, [w, h]: [i32; 2]) {
    let (format, numbers) = match *inside {
        // Blue first, which is the only order it takes.
        RGBA8 => (0x80E1, 0x8367),
        R32F => (0x1903, 0x1406),
        _ => (0x1908, 0x1406),
    };
    // SAFETY: the game's context is current, and the surface has this size and kind.
    // `picture` notices if OpenGL refuses.
    unsafe {
        let context = CGLGetCurrentContext();
        CGLTexImageIOSurface2D(context, SHARED, *inside, w, h, format, numbers, surface, 0);
    }
}

impl Gl {
    /// Give the bound texture this surface.
    ///
    /// # Safety
    /// The size and kind describe the surface.
    pub(super) unsafe fn fill(
        &self,
        surface: Handle,
        _bytes: u64,
        inside: u32,
        size: [i32; 2],
    ) -> Memory {
        for name in [0x2800, 0x2801] {
            // SAFETY: only how our own texture is read.
            unsafe { glTexParameteri(SHARED, name, NEAREST as i32) };
        }
        let memory = Memory(surface, inside);
        show(&memory, size);
        memory
    }
    /// The surface goes with its last owner.
    ///
    /// # Safety
    /// None here.
    pub(super) unsafe fn free(&self, _: &Memory) {}
    /// Send everything written to these pictures so far. Metal then waits for it.
    pub fn hand_over(&self, _: &[&Picture], _: Option<u32>) {
        self.mark(None);
        // SAFETY: no conditions.
        unsafe { glFlush() };
    }
    /// `Share` has seen to it that Metal's work is on its way. OpenGL only looks at
    /// it again when it gets the surface anew.
    pub(super) fn wait(&self, _: Option<u32>, all: &[&Picture]) {
        for p in all {
            // SAFETY: a texture of ours. Nothing else uses this kind.
            unsafe { glBindTexture(SHARED, p.texture) };
            show(&p.memory, p.size);
        }
        // SAFETY: as above.
        unsafe { glBindTexture(SHARED, 0) };
    }
}
