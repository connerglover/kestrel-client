//! What Vulkan shares: memory and semaphores.
use super::*;

/// How shaders start, and how they read a shared picture.
macro_rules! head {
    () => {
        "#version 130
#define SHARED sampler2D
#define look(s) textureLod(s, at, 0.0)
"
    };
}
pub(super) use head;
pub const SHARED: u32 = TEXTURE_2D;
pub const SHARED_BINDING: u32 = TEXTURE_BINDING;
const DEDICATED: u32 = 0x9581;
/// How the other device names what it shares: a handle on Windows, a file elsewhere.
const OPAQUE: u32 = if cfg!(windows) { 0x9587 } else { 0x9586 };
const EXTENSIONS: u32 = 0x1F03;
const DEVICE_COUNT: u32 = 0x9596;
const DEVICE_UUID: u32 = 0x9597;
/// How a picture is arranged when it changes hands.
pub const TO_DRAW: u32 = 0x958E;
pub const TO_READ: u32 = 0x9591;

/// What the other device hands over.
#[cfg(windows)]
pub type Handle = *mut c_void;
#[cfg(not(windows))]
pub type Handle = i32;
#[cfg(windows)]
pub const IMPORT_MEMORY: &CStr = c"glImportMemoryWin32HandleEXT";
#[cfg(not(windows))]
pub const IMPORT_MEMORY: &CStr = c"glImportMemoryFdEXT";
#[cfg(windows)]
const IMPORT_SIGNAL: &CStr = c"glImportSemaphoreWin32HandleEXT";
#[cfg(not(windows))]
const IMPORT_SIGNAL: &CStr = c"glImportSemaphoreFdEXT";

/// Signals between both devices. Without them each side waits until the other is done.
pub struct Signals {
    gen_semaphores: unsafe extern "system" fn(i32, *mut u32),
    import: unsafe extern "system" fn(u32, u32, Handle),
    signal: Pass,
    wait: Pass,
}
type Pass = unsafe extern "system" fn(u32, u32, *const u32, u32, *const u32, *const u32);
impl Signals {
    pub fn load() -> Option<Self> {
        // SAFETY: the list ends with a zero, and the types are the ones the
        // extension documents. Outside Windows a call is found even if no driver
        // has it, so the list decides there.
        unsafe {
            let all = glGetString(EXTENSIONS);
            let listed = !all.is_null()
                && CStr::from_ptr(all)
                    .to_string_lossy()
                    .contains("GL_EXT_semaphore_fd");
            if !cfg!(windows) && !listed {
                return None;
            }
            let pass = |name| {
                let found = find(name).ok()?;
                Some(std::mem::transmute::<*const c_void, Pass>(found))
            };
            Some(Self {
                gen_semaphores: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(i32, *mut u32),
                >(find(c"glGenSemaphoresEXT").ok()?),
                import: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(u32, u32, Handle),
                >(find(IMPORT_SIGNAL).ok()?),
                signal: pass(c"glSignalSemaphoreEXT")?,
                wait: pass(c"glWaitSemaphoreEXT")?,
            })
        }
    }
}

/// Memory from the other device.
pub type Memory = u32;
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
    /// Whether this driver can take signals from the other device.
    pub fn signals(&self) -> bool {
        self.signals.is_some()
    }
    pub fn semaphore(&self, handle: Handle) -> Result<u32, String> {
        let s = self.signals.as_ref().ok_or("No signals to share.")?;
        let mut name = 0;
        // SAFETY: the handle was just exported for this.
        unsafe {
            (s.gen_semaphores)(1, &mut name);
            (s.import)(name, OPAQUE, handle);
        }
        check("share a signal")?;
        Ok(name)
    }
    /// Give the bound texture what the handle stands for.
    ///
    /// # Safety
    /// The handle, byte count and size describe one exported picture.
    pub(super) unsafe fn fill(
        &self,
        handle: Handle,
        bytes: u64,
        inside: u32,
        size: [i32; 2],
    ) -> Memory {
        let mut memory = 0;
        // SAFETY: as the caller promises.
        unsafe {
            (self.create_memory)(1, &mut memory);
            (self.memory_setting)(memory, DEDICATED, &1);
            (self.import_memory)(memory, bytes, OPAQUE, handle);
            (self.storage)(TEXTURE_2D, 1, inside, size[0], size[1], memory, 0);
        }
        memory
    }
    /// # Safety
    /// Nothing uses its picture any more.
    pub(super) unsafe fn free(&self, memory: &Memory) {
        // SAFETY: as the caller promises.
        unsafe { (self.delete_memory)(1, memory) };
    }
    /// Signal when everything written to these pictures so far is ready, or wait for it.
    pub fn hand_over(&self, to: &[&Picture], ready: Option<u32>) {
        let names: Vec<u32> = to.iter().map(|p| p.texture).collect();
        let layouts = vec![TO_READ; to.len()];
        self.mark(None);
        let (Some(s), Some(ready)) = (&self.signals, ready) else {
            return self.finish();
        };
        // SAFETY: as many layouts as textures.
        unsafe {
            (s.signal)(
                ready,
                0,
                std::ptr::null(),
                names.len() as u32,
                names.as_ptr(),
                layouts.as_ptr(),
            );
            glFlush();
        }
    }
    /// Until Kestrel's part is done. Without a signal it is by now.
    pub(super) fn wait(&self, done: Option<u32>, all: &[&Picture]) {
        if let (Some(s), Some(done)) = (&self.signals, done) {
            let names: Vec<u32> = all.iter().map(|p| p.texture).collect();
            let layouts = vec![TO_DRAW; all.len()];
            // SAFETY: as many layouts as textures.
            unsafe {
                (s.wait)(
                    done,
                    0,
                    std::ptr::null(),
                    names.len() as u32,
                    names.as_ptr(),
                    layouts.as_ptr(),
                );
            }
        }
    }
}
