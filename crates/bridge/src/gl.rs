//! The few OpenGL calls needed to pass pictures to and from the game's window.
#![allow(clippy::too_many_arguments)]
use kestrel_render::{
    Part,
    clock::{Times, between},
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::{CStr, c_char, c_void},
};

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
    fn glPushAttrib(what: u32);
    fn glPopAttrib();
    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    fn glClear(what: u32);
    fn glDrawArrays(kind: u32, first: i32, count: i32);
    fn glColorMask(r: u8, g: u8, b: u8, a: u8);
    fn glTexParameteri(kind: u32, name: u32, value: i32);
    fn glTexImage2D(
        kind: u32,
        level: i32,
        inside: i32,
        w: i32,
        h: i32,
        border: i32,
        format: u32,
        numbers: u32,
        data: *const c_void,
    );
}

/// Turns the game's depth into blocks, with the first row on top.
const VERTEX: &CStr = c"#version 130
out vec2 at;
void main() {
  vec2 p = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0;
  at = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";
const FRAGMENT: &CStr = c"#version 130
uniform sampler2D depth;
uniform vec2 shape;
in vec2 at;
out vec4 far;
void main() {
  float d = textureLod(depth, at, 0.0).r;
  // Seen from the sun there is no perspective, so depth is already even.
  far = vec4(shape.y == 0.0 ? d : shape.y / (d * 2.0 - 1.0 + shape.x));
}";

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
const R32F: u32 = 0x822E;
const DEPTH_24: u32 = 0x81A6;
const DEPTH_FORMAT: u32 = 0x1902;
const UNSIGNED: u32 = 0x1405;
const DEPTH_BIT: u32 = 0x100;
const DEPTH_PART: u32 = 0x8D00;
const TIMESTAMP: u32 = 0x8E28;
const ANSWER: u32 = 0x8866;
const ANSWERED: u32 = 0x8867;
const EVERYTHING: u32 = 0x000F_FFFF;
const TRIANGLES: u32 = 4;
const PROGRAM: u32 = 0x8B8D;
const TEXTURE_0: u32 = 0x84C0;
const DEDICATED: u32 = 0x9581;
const OPAQUE_WIN32: u32 = 0x9587;
const DEVICE_COUNT: u32 = 0x9596;
const DEVICE_UUID: u32 = 0x9597;
/// How a picture is arranged when it changes hands.
pub const TO_DRAW: u32 = 0x958E;
pub const TO_READ: u32 = 0x9591;

macro_rules! calls {
    ($($field:ident $name:literal ($($arg:ty),*) $(-> $out:ty)?;)*) => {
        pub struct Gl { meter: RefCell<Option<Meter>>, sun: RefCell<Option<Sun>>, stamps: RefCell<Option<Stamps>>, $($field: unsafe extern "system" fn($($arg),*) $(-> $out)?,)* }
        impl Gl {
            /// Needs the game's OpenGL context on this thread.
            pub fn load() -> Result<Self, String> {
                Ok(Self { meter: None.into(), sun: None.into(), stamps: Stamps::load().into(), $($field: {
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
    active c"glActiveTexture" (u32);
    use_program c"glUseProgram" (u32);
    create_shader c"glCreateShader" (u32) -> u32;
    source c"glShaderSource" (u32, i32, *const *const c_char, *const i32);
    compile c"glCompileShader" (u32);
    create_program c"glCreateProgram" () -> u32;
    attach_shader c"glAttachShader" (u32, u32);
    link c"glLinkProgram" (u32);
    program_number c"glGetProgramiv" (u32, u32, *mut i32);
    uniform c"glGetUniformLocation" (u32, *const c_char) -> i32;
    set_two c"glUniform2f" (i32, f32, f32);
}

/// Most marks in one frame.
const STAMPS: usize = 64;
/// How long the card took for the game's own work. Kestrel runs without it too.
struct Stamps {
    stamp: unsafe extern "system" fn(u32, u32),
    number: unsafe extern "system" fn(u32, u32, *mut i32),
    long: unsafe extern "system" fn(u32, u32, *mut u64),
    free: Vec<Vec<u32>>,
    /// Frames whose times the card hasn't answered yet, oldest first.
    sent: VecDeque<Batch>,
    here: Option<Batch>,
}
struct Batch {
    frame: u64,
    names: Vec<u32>,
    marks: Vec<Option<Part>>,
}
impl Stamps {
    fn load() -> Option<Self> {
        type Gen = unsafe extern "system" fn(i32, *mut u32);
        // SAFETY: the types are the ones OpenGL 3.3 documents.
        let mut all = unsafe {
            let gen_queries: Gen = std::mem::transmute(find(c"glGenQueries").ok()?);
            let new = || {
                let mut names = vec![0; STAMPS];
                gen_queries(STAMPS as i32, names.as_mut_ptr());
                names
            };
            Self {
                free: (0..5).map(|_| new()).collect(),
                stamp: std::mem::transmute::<*const c_void, unsafe extern "system" fn(u32, u32)>(
                    find(c"glQueryCounter").ok()?,
                ),
                number: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(u32, u32, *mut i32),
                >(find(c"glGetQueryObjectiv").ok()?),
                long: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(u32, u32, *mut u64),
                >(find(c"glGetQueryObjectui64v").ok()?),
                sent: VecDeque::new(),
                here: None,
            }
        };
        all.free.retain(|names| !names.contains(&0));
        (!all.free.is_empty()).then_some(all)
    }
    fn mark(&mut self, part: Option<Part>) {
        if let Some(b) = &mut self.here
            && b.marks.len() < STAMPS
            && b.marks.last() != Some(&part)
        {
            // SAFETY: the name was made for this and has no answer waiting.
            unsafe { (self.stamp)(b.names[b.marks.len()], TIMESTAMP) };
            b.marks.push(part);
        }
    }
}

/// Where the game draws its things as the sun sees them.
struct Sun {
    texture: u32,
    frame: u32,
    size: i32,
    /// What to go back to: both frames and the part being drawn to.
    before: Option<(u32, u32, [i32; 4])>,
}
/// Reads the game's depth, which can't be shared directly.
struct Meter {
    program: u32,
    shape: i32,
    texture: u32,
    frame: u32,
    size: [i32; 2],
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Color,
    Distance,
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
    fn meter(&self, size: [i32; 2]) -> Result<Meter, String> {
        let (mut texture, mut frame, mut linked) = (0, 0, 0);
        let bound = get(TEXTURE_BINDING);
        // SAFETY: the texts end with a zero, and only new names are changed.
        unsafe {
            let program = (self.create_program)();
            for (kind, text) in [(0x8B31, VERTEX), (0x8B30, FRAGMENT)] {
                let shader = (self.create_shader)(kind);
                (self.source)(shader, 1, &text.as_ptr(), std::ptr::null());
                (self.compile)(shader);
                (self.attach_shader)(program, shader);
            }
            (self.link)(program);
            (self.program_number)(program, 0x8B82, &mut linked);
            if linked == 0 {
                return Err("This graphics driver can't measure the game's depth.".into());
            }
            glGenTextures(1, &mut texture);
            (self.gen_frames)(1, &mut frame);
            glBindTexture(TEXTURE_2D, texture);
            for name in [0x2800, 0x2801] {
                glTexParameteri(TEXTURE_2D, name, NEAREST as i32);
            }
            glBindTexture(TEXTURE_2D, bound);
            let shape = (self.uniform)(program, c"shape".as_ptr());
            Ok(Meter {
                program,
                shape,
                texture,
                frame,
                size,
            })
        }
    }
    /// Write how many blocks away everything in the game's depth is.
    pub fn measure(&self, to: &Picture, shape: [f32; 2]) -> Result<(), String> {
        let mut slot = self.meter.borrow_mut();
        let new = slot.as_ref().is_none_or(|m| m.size != to.size);
        if slot.is_none() {
            *slot = Some(self.meter(to.size)?);
        }
        let Some(m) = &mut *slot else { return Ok(()) };
        m.size = to.size;
        let [w, h] = m.size;
        let (read, draw) = (get(READ_BINDING), get(DRAW_BINDING));
        // SAFETY: only our own names are written, and every setting is put back.
        unsafe {
            glPushAttrib(EVERYTHING);
            (self.active)(TEXTURE_0);
            glBindTexture(TEXTURE_2D, m.texture);
            if new {
                let none = std::ptr::null();
                let inside = DEPTH_24 as i32;
                glTexImage2D(TEXTURE_2D, 0, inside, w, h, 0, DEPTH_FORMAT, UNSIGNED, none);
                (self.bind_frame)(DRAW, m.frame);
                (self.attach)(DRAW, DEPTH_PART, TEXTURE_2D, m.texture, 0);
            }
            glDisable(SCISSOR);
            (self.bind_frame)(READ, draw);
            (self.bind_frame)(DRAW, m.frame);
            (self.blit)(0, 0, w, h, 0, 0, w, h, DEPTH_BIT, NEAREST);
            self.convert(m, to, shape);
            (self.bind_frame)(READ, read);
            (self.bind_frame)(DRAW, draw);
            glPopAttrib();
        }
        if new {
            check("measure the game's depth")?;
        }
        Ok(())
    }
    /// Fill `to` from the depth picture that is bound.
    ///
    /// # Safety
    /// The caller puts attributes and frames back afterwards.
    unsafe fn convert(&self, m: &Meter, to: &Picture, shape: [f32; 2]) {
        let program = get(PROGRAM);
        // SAFETY: only `to` is written.
        unsafe {
            // Scissor, depth, alpha, blending, face, stencil and logic tests.
            for what in [
                SCISSOR, 0x0B71, 0x0BC0, 0x0BE2, 0x0B44, 0x0B90, 0x0BF2, 0x0B60,
            ] {
                glDisable(what);
            }
            (self.bind_frame)(DRAW, to.frame);
            glViewport(0, 0, to.size[0], to.size[1]);
            glColorMask(1, 1, 1, 1);
            (self.use_program)(m.program);
            (self.set_two)(m.shape, shape[0], shape[1]);
            glDrawArrays(TRIANGLES, 0, 3);
            (self.use_program)(program);
        }
    }
    /// From here on the game draws into an empty depth picture of the sun's,
    /// until `leave_sun`.
    pub fn enter_sun(&self, size: i32) -> Result<(), String> {
        let mut slot = self.sun.borrow_mut();
        let new = slot.as_ref().is_none_or(|s| s.size != size);
        let bound = get(TEXTURE_BINDING);
        let mut port = [0; 4];
        // SAFETY: names are made before use, and bindings are put back here or
        // in `leave_sun`.
        unsafe {
            if new {
                let (mut texture, mut frame) = (0, 0);
                if let Some(old) = &*slot {
                    (texture, frame) = (old.texture, old.frame);
                } else {
                    glGenTextures(1, &mut texture);
                    (self.gen_frames)(1, &mut frame);
                }
                glBindTexture(TEXTURE_2D, texture);
                for name in [0x2800, 0x2801] {
                    glTexParameteri(TEXTURE_2D, name, NEAREST as i32);
                }
                let none = std::ptr::null();
                let inside = DEPTH_24 as i32;
                glTexImage2D(
                    TEXTURE_2D,
                    0,
                    inside,
                    size,
                    size,
                    0,
                    DEPTH_FORMAT,
                    UNSIGNED,
                    none,
                );
                glBindTexture(TEXTURE_2D, bound);
                *slot = Some(Sun {
                    texture,
                    frame,
                    size,
                    before: None,
                });
            }
            glGetIntegerv(0x0BA2, port.as_mut_ptr());
        }
        let Some(sun) = &mut *slot else { return Ok(()) };
        sun.before = Some((get(READ_BINDING), get(DRAW_BINDING), port));
        // SAFETY: as above.
        let status = unsafe {
            for kind in [READ, DRAW] {
                (self.bind_frame)(kind, sun.frame);
            }
            if new {
                (self.attach)(DRAW, DEPTH_PART, TEXTURE_2D, sun.texture, 0);
            }
            glViewport(0, 0, size, size);
            glClear(DEPTH_BIT);
            // Asking makes the driver wait, so only ask about a new picture.
            if new { (self.check)(DRAW) } else { COMPLETE }
        };
        drop(slot);
        if new {
            check("make a shadow picture")?;
        }
        if status != COMPLETE {
            self.leave_sun(None)?;
            return Err("OpenGL refused a shadow picture.".into());
        }
        Ok(())
    }
    /// Back to the game's own picture. What the sun saw goes into `to`.
    pub fn leave_sun(&self, to: Option<&Picture>) -> Result<(), String> {
        let mut slot = self.sun.borrow_mut();
        let Some(sun) = &mut *slot else { return Ok(()) };
        let Some((read, draw, [x, y, w, h])) = sun.before.take() else {
            return Ok(());
        };
        // SAFETY: every setting is put back.
        unsafe {
            if let (Some(to), Some(m)) = (to, &*self.meter.borrow()) {
                glPushAttrib(EVERYTHING);
                (self.active)(TEXTURE_0);
                glBindTexture(TEXTURE_2D, sun.texture);
                self.convert(m, to, [0.; 2]);
                glPopAttrib();
            }
            (self.bind_frame)(READ, read);
            (self.bind_frame)(DRAW, draw);
            glViewport(x, y, w, h);
        }
        Ok(())
    }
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
        kind: Kind,
    ) -> Result<Picture, String> {
        let inside = if kind == Kind::Color { RGBA8 } else { R32F };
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
            (self.storage)(TEXTURE_2D, 1, inside, size[0], size[1], memory, 0);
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
    /// Keep a copy of what the game has drawn.
    pub fn keep(&self, to: &Picture) {
        self.copy(get(DRAW_BINDING), to.frame, to.size);
    }
    /// From here on the card works on this part of the game, or on something else.
    pub fn mark(&self, part: Option<Part>) {
        if let Some(s) = &mut *self.stamps.borrow_mut() {
            s.mark(part);
        }
    }
    pub fn knows_times(&self) -> bool {
        self.stamps.borrow().is_some()
    }
    /// A frame is over. `next` is the number of the one that starts, if it should
    /// be measured.
    pub fn frame(&self, next: Option<u64>) {
        let Some(s) = &mut *self.stamps.borrow_mut() else {
            return;
        };
        s.mark(None);
        s.sent.extend(s.here.take());
        if let (Some(frame), true) = (next, s.sent.len() < 5)
            && let Some(names) = s.free.pop()
        {
            let marks = Vec::new();
            s.here = Some(Batch {
                frame,
                names,
                marks,
            });
        }
    }
    /// What the card spent on earlier frames, by their numbers.
    pub fn answers(&self) -> Vec<(u64, Times)> {
        let mut all = Vec::new();
        let Some(s) = &mut *self.stamps.borrow_mut() else {
            return all;
        };
        while let Some(b) = s.sent.front() {
            let count = b.marks.len();
            let mut there = 1;
            // SAFETY: these names were all used, and asking doesn't wait.
            unsafe {
                if count > 0 {
                    (s.number)(b.names[count - 1], ANSWERED, &mut there);
                }
                if there == 0 {
                    break;
                }
                let read = |i: usize| {
                    let mut at = 0;
                    (s.long)(b.names[i], ANSWER, &mut at);
                    (b.marks[i], at)
                };
                let marks: Vec<_> = (0..count).map(read).collect();
                all.push((b.frame, between(&marks, 1.)));
            }
            s.free.extend(s.sent.pop_front().map(|b| b.names));
        }
        all
    }
    /// Signal when everything written to these pictures so far is ready.
    pub fn hand_over(&self, to: &[&Picture], ready: u32) {
        let names: Vec<u32> = to.iter().map(|p| p.texture).collect();
        let layouts = vec![TO_READ; to.len()];
        self.mark(None);
        // SAFETY: as many layouts as textures.
        unsafe {
            (self.signal)(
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
    /// Wait for the finished picture and put it where the game is drawing.
    /// That is work for `part`.
    pub fn take_back(&self, from: &Picture, done: u32, part: Part) {
        // SAFETY: one texture and one layout.
        unsafe { (self.wait)(done, 0, std::ptr::null(), 1, &from.texture, &TO_DRAW) };
        self.mark(Some(part));
        self.copy(from.frame, get(DRAW_BINDING), from.size);
    }
    pub fn finish(&self) {
        // SAFETY: no conditions.
        unsafe { glFinish() };
    }
}
