//! The few OpenGL calls needed to pass pictures to and from the game's window.
#![allow(clippy::too_many_arguments)]
use kestrel_render::{
    Part,
    clock::{Times, between},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::{CStr, c_char, c_void},
};

#[cfg_attr(windows, link(name = "opengl32"))]
#[cfg_attr(target_os = "macos", link(name = "OpenGL", kind = "framework"))]
#[cfg_attr(not(any(windows, target_os = "macos")), link(name = "GL"))]
unsafe extern "system" {
    #[cfg(not(target_os = "macos"))]
    #[cfg_attr(windows, link_name = "wglGetProcAddress")]
    #[cfg_attr(not(windows), link_name = "glXGetProcAddressARB")]
    fn look_up(name: *const c_char) -> *const c_void;
    fn glGetString(name: u32) -> *const c_char;
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glDisable(what: u32);
    fn glEnable(what: u32);
    fn glDepthFunc(how: u32);
    fn glBlendFunc(from: u32, to: u32);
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
    fn glFrontFace(way: u32);
    fn glDepthMask(write: u8);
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

/// A Mac has every call it knows in the framework itself.
#[cfg(target_os = "macos")]
unsafe fn look_up(name: *const c_char) -> *const c_void {
    unsafe extern "C" {
        fn dlsym(library: *mut c_void, name: *const c_char) -> *const c_void;
    }
    // SAFETY: a plain lookup by name, in everything that is loaded (RTLD_DEFAULT).
    unsafe { dlsym(-2_isize as *mut c_void, name) }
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

/// Draws the hand once more, to know what each of its pixels shows: which way it
/// faces and where on the sheet of block pictures it is. `game.wgsl` reads this.
const HAND_VERTEX: &CStr = c"#version 130
out vec3 place;
out vec4 tint;
out vec2 on;
void main() {
  vec4 v = gl_ModelViewMatrix * gl_Vertex;
  place = v.xyz;
  tint = gl_Color;
  on = (gl_TextureMatrix[0] * gl_MultiTexCoord0).xy;
  gl_Position = gl_ProjectionMatrix * v;
  // The first row is on top for Kestrel.
  gl_Position.y = -gl_Position.y;
}";
const HAND_FRAGMENT: &CStr = c"#version 130
uniform sampler2D pic;
uniform ivec2 sheet;
uniform int shimmer;
in vec3 place;
in vec4 tint;
in vec2 on;
float whole(float v, float most) { return floor(clamp(v, 0.0, 1.0) * most + 0.5); }
void main() {
  vec4 texel = texture2D(pic, on) * tint;
  vec2 du = dFdx(on); vec2 dv = dFdy(on);
  vec3 px = dFdx(place); vec3 py = dFdy(place);
  if (shimmer == 0 && texel.a < 0.92) discard;
  gl_FragData[1] = vec4(texel.rgb, shimmer == 0 ? 1.0 : texel.a);
  vec3 n = cross(px, py);
  n = dot(n, n) > 0.0 ? normalize(n) : vec3(0.0, 0.0, 1.0);
  if (dot(n, place) > 0.0) n = -n;
  // Folded into a square, in 12 bits each.
  vec2 o = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
  if (n.z < 0.0) o = (1.0 - abs(o.yx)) * vec2(o.x < 0.0 ? -1.0 : 1.0, o.y < 0.0 ? -1.0 : 1.0);
  vec2 q = vec2(whole(o.x * 0.5 + 0.5, 4095.0), whole(o.y * 0.5 + 0.5, 4095.0));
  // The same steps as `held_frame` in the shader, so that both agree.
  o = q / 4095.0 * 2.0 - 1.0;
  vec3 m = vec3(o, 1.0 - abs(o.x) - abs(o.y));
  if (m.z < 0.0) m.xy = (1.0 - abs(m.yx)) * vec2(m.x < 0.0 ? -1.0 : 1.0, m.y < 0.0 ? -1.0 : 1.0);
  m = normalize(m);
  vec3 side = normalize(cross(m, abs(m.y) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 1.0, 0.0)));
  vec3 up = cross(side, m);
  float det = du.x * dv.y - du.y * dv.x;
  float way = det < 0.0 ? -1.0 : 1.0;
  vec3 across = (px * dv.y - py * du.y) * way;
  vec3 down = (py * du.x - px * dv.x) * way;
  float turn = atan(dot(across, up), dot(across, side)) / 6.2831853 + 0.5;
  float mirrored = dot(cross(m, across), down) > 0.0 ? 1.0 : 0.0;
  ivec2 size = textureSize(pic, 0);
  float fine = 0.0;
  if (size == sheet) {
    float wide = max(length(du * vec2(size)), length(dv * vec2(size)));
    fine = 1.0 + floor(clamp(log2(max(wide, 1.0)), 0.0, 15.0) * 16.0);
  }
  gl_FragData[0] = vec4(q.x * 4096.0 + q.y,
                        whole(on.x, 65535.0) * 256.0 + mod(floor(turn * 128.0), 128.0) * 2.0 + mirrored,
                        whole(on.y, 65535.0) * 256.0 + fine, 1.0);
}";

/// Lays a picture over the game's, either where blocks are or by its opacity.
const LAY: &CStr = c"#version 130
uniform sampler2D color;
uniform sampler2D depth;
uniform int clear;
in vec2 at;
void main() {
  float d = clear == 1 ? 0.0 : textureLod(depth, at, 0.0).r;
  vec4 c = textureLod(color, at, 0.0);
  if (d >= 1.0 || (clear == 1 && c.a == 0.0)) discard;
  gl_FragColor = c;
  gl_FragDepth = d;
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
const RGBA32F: u32 = 0x8814;
const CLOCKWISE: u32 = 0x900;
const COUNTER: u32 = 0x901;
const DEPTH_24: u32 = 0x81A6;
const DEPTH_FORMAT: u32 = 0x1902;
const UNSIGNED: u32 = 0x1405;
const DEPTH_BIT: u32 = 0x100;
const DEPTH_PART: u32 = 0x8D00;
const TIMESTAMP: u32 = 0x8E28;
const ANSWER: u32 = 0x8866;
const ANSWERED: u32 = 0x8867;
const DEPTH_BUFFER_BIT: u32 = 0x100;
const SCISSOR_BIT: u32 = 0x0008_0000;
const EVERYTHING: u32 = 0x000F_FFFF;
const TRIANGLES: u32 = 4;
const TEXTURE_0: u32 = 0x84C0;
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
const IMPORT_MEMORY: &CStr = c"glImportMemoryWin32HandleEXT";
#[cfg(not(windows))]
const IMPORT_MEMORY: &CStr = c"glImportMemoryFdEXT";
#[cfg(windows)]
const IMPORT_SIGNAL: &CStr = c"glImportSemaphoreWin32HandleEXT";
#[cfg(not(windows))]
const IMPORT_SIGNAL: &CStr = c"glImportSemaphoreFdEXT";

macro_rules! calls {
    ($($field:ident $name:tt ($($arg:ty),*) $(-> $out:ty)?;)*) => {
        pub struct Gl { signals: Option<Signals>, known: Cell<Option<u32>>, meter: RefCell<Option<Meter>>, sun: RefCell<Option<Sun>>, hand: RefCell<Option<Hand>>, layer: Cell<Option<(u32, i32)>>, stamps: RefCell<Option<Stamps>>, $($field: unsafe extern "system" fn($($arg),*) $(-> $out)?,)* }
        impl Gl {
            /// Needs the game's OpenGL context on this thread.
            pub fn load() -> Result<Self, String> {
                Ok(Self { signals: Signals::load(), known: None.into(), meter: None.into(), sun: None.into(), hand: None.into(), layer: None.into(), stamps: Stamps::load().into(), $($field: {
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
    let p = unsafe { look_up(name.as_ptr()) };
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
    import_memory IMPORT_MEMORY (u32, u64, u32, Handle);
    storage c"glTexStorageMem2DEXT" (u32, i32, u32, i32, i32, u32, u64);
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
    set_whole c"glUniform1i" (i32, i32);
    set_wholes c"glUniform2i" (i32, i32, i32);
    draw_to c"glDrawBuffers" (i32, *const u32);
    clear_one c"glClearBufferfv" (u32, i32, *const f32);
    mask_one c"glColorMaski" (u32, u8, u8, u8, u8);
}

/// Signals between both devices. Without them each side waits until the other is done.
struct Signals {
    gen_semaphores: unsafe extern "system" fn(i32, *mut u32),
    import: unsafe extern "system" fn(u32, u32, Handle),
    signal: Pass,
    wait: Pass,
}
type Pass = unsafe extern "system" fn(u32, u32, *const u32, u32, *const u32, *const u32);
impl Signals {
    fn load() -> Option<Self> {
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
    before: Option<(u32, [i32; 2])>,
}
/// Where the game draws the hand once more, to say what it is made of.
struct Hand {
    program: u32,
    sheet: i32,
    shimmer: i32,
    frame: u32,
    /// What to go back to: both frames and the program.
    before: Option<u32>,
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
    /// Four exact numbers.
    Numbers,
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
    fn program(&self, vertex: &CStr, fragment: &CStr) -> Option<u32> {
        let mut linked = 0;
        // SAFETY: the texts end with a zero.
        let program = unsafe {
            let program = (self.create_program)();
            for (kind, text) in [(0x8B31, vertex), (0x8B30, fragment)] {
                let shader = (self.create_shader)(kind);
                (self.source)(shader, 1, &text.as_ptr(), std::ptr::null());
                (self.compile)(shader);
                (self.attach_shader)(program, shader);
            }
            (self.link)(program);
            (self.program_number)(program, 0x8B82, &mut linked);
            program
        };
        (linked != 0).then_some(program)
    }
    /// From here on the game draws what its hand is made of, until `leave_hand`.
    /// `measure` ran before with the same size. `sheet` is that of the block
    /// pictures.
    pub fn enter_hand(&self, to: [&Picture; 2], sheet: [u32; 2]) -> Result<(), String> {
        let meter = self.meter.borrow();
        let Some(depth) = meter.as_ref().filter(|m| m.size == to[0].size) else {
            return Err("The hand came before the world.".into());
        };
        let mut slot = self.hand.borrow_mut();
        if slot.is_none() {
            let program = self
                .program(HAND_VERTEX, HAND_FRAGMENT)
                .ok_or("This graphics driver can't look at the held item.")?;
            let mut frame = 0;
            // SAFETY: a new name, and names that end with a zero.
            *slot = Some(unsafe {
                (self.gen_frames)(1, &mut frame);
                Hand {
                    program,
                    sheet: (self.uniform)(program, c"sheet".as_ptr()),
                    shimmer: (self.uniform)(program, c"shimmer".as_ptr()),
                    frame,
                    before: None,
                }
            });
        }
        let Some(hand) = &mut *slot else {
            return Ok(());
        };
        hand.before = Some(self.target());
        // SAFETY: only our own pictures are written, and `leave_hand` puts
        // everything back.
        unsafe {
            (self.bind_frame)(DRAW, hand.frame);
            for (i, p) in (0..).zip(to) {
                (self.attach)(DRAW, COLOR_0 + i, TEXTURE_2D, p.texture, 0);
            }
            (self.attach)(DRAW, DEPTH_PART, TEXTURE_2D, depth.texture, 0);
            (self.draw_to)(2, [COLOR_0, COLOR_0 + 1].as_ptr());
            glPushAttrib(DEPTH_BUFFER_BIT);
            glDepthMask(1);
            for i in 0..2 {
                (self.clear_one)(0x1800, i, [0.; 4].as_ptr());
            }
            (self.clear_one)(0x1801, 0, &1.);
            glPopAttrib();
            glFrontFace(CLOCKWISE);
            (self.use_program)(hand.program);
            (self.set_wholes)(hand.sheet, sheet[0] as i32, sheet[1] as i32);
            (self.set_whole)(hand.shimmer, 0);
        }
        Ok(())
    }
    /// The shimmer of enchanted things only adds to the color.
    pub fn shimmer(&self, on: bool) {
        let slot = self.hand.borrow();
        let Some(hand) = slot.as_ref().filter(|h| h.before.is_some()) else {
            return;
        };
        let write = u8::from(!on);
        // SAFETY: our program is in use between `enter_hand` and `leave_hand`.
        unsafe {
            (self.mask_one)(0, write, write, write, write);
            (self.mask_one)(1, 1, 1, 1, write);
            (self.set_whole)(hand.shimmer, i32::from(on));
        }
    }
    pub fn leave_hand(&self) {
        let mut slot = self.hand.borrow_mut();
        let Some(game) = slot.as_mut().and_then(|h| h.before.take()) else {
            return;
        };
        // SAFETY: back to what `enter_hand` found.
        unsafe {
            (self.bind_frame)(READ, game);
            (self.bind_frame)(DRAW, game);
            (self.use_program)(0);
            glFrontFace(COUNTER);
        }
    }
    fn meter(&self, size: [i32; 2]) -> Result<Meter, String> {
        let (mut texture, mut frame) = (0, 0);
        let bound = get(TEXTURE_BINDING);
        let program = self
            .program(VERTEX, FRAGMENT)
            .ok_or("This graphics driver can't measure the game's depth.")?;
        // SAFETY: only new names are changed.
        unsafe {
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
        let game = self.target();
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
            (self.bind_frame)(READ, game);
            (self.bind_frame)(DRAW, m.frame);
            (self.blit)(0, 0, w, h, 0, 0, w, h, DEPTH_BIT, NEAREST);
            self.convert(m, to, shape);
            (self.bind_frame)(READ, game);
            (self.bind_frame)(DRAW, game);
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
            (self.use_program)(0);
        }
    }
    /// Wait for a picture of Kestrel's and lay it over what the game has drawn.
    /// With `depth` the game's next things can be behind it.
    pub fn lay(
        &self,
        color: &Picture,
        depth: Option<&Picture>,
        done: Option<u32>,
        part: Part,
    ) -> Result<(), String> {
        let (program, clear) = match self.layer.get() {
            Some(made) => made,
            None => {
                let program = self
                    .program(VERTEX, LAY)
                    .ok_or("This graphics driver can't show the world.")?;
                // SAFETY: a new program, and names that end with a zero.
                unsafe {
                    (self.use_program)(program);
                    (self.set_whole)((self.uniform)(program, c"depth".as_ptr()), 1);
                    let clear = (self.uniform)(program, c"clear".as_ptr());
                    (self.use_program)(0);
                    self.layer.set(Some((program, clear)));
                    (program, clear)
                }
            }
        };
        let all: Vec<u32> = [Some(color), depth]
            .iter()
            .flatten()
            .map(|p| p.texture)
            .collect();
        self.wait(done, &all);
        // SAFETY: every setting is put back.
        unsafe {
            self.mark(Some(part));
            glPushAttrib(EVERYTHING);
            for what in [SCISSOR, 0x0BC0, 0x0BE2, 0x0B44, 0x0B90, 0x0BF2, 0x0B60] {
                glDisable(what);
            }
            for i in (0..all.len()).rev() {
                (self.active)(TEXTURE_0 + i as u32);
                glBindTexture(TEXTURE_2D, all[i]);
            }
            glColorMask(1, 1, 1, 1);
            if depth.is_some() {
                glEnable(0x0B71);
                glDepthFunc(0x0203);
                glDepthMask(1);
            } else {
                glDisable(0x0B71);
                glEnable(0x0BE2);
                glBlendFunc(1, 0x0303);
            }
            (self.use_program)(program);
            (self.set_whole)(clear, i32::from(depth.is_none()));
            glDrawArrays(TRIANGLES, 0, 3);
            (self.use_program)(0);
            glPopAttrib();
        }
        Ok(())
    }
    /// From here on the game draws into an empty depth picture of the sun's,
    /// until `leave_sun`.
    pub fn enter_sun(&self, size: i32) -> Result<(), String> {
        let mut slot = self.sun.borrow_mut();
        let new = slot.as_ref().is_none_or(|s| s.size != size);
        // SAFETY: names are made before use, and bindings are put back here or
        // in `leave_sun`.
        unsafe {
            if new {
                self.forget_errors();
                let bound = get(TEXTURE_BINDING);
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
        }
        let Some(sun) = &mut *slot else { return Ok(()) };
        let whole = self.meter.borrow().as_ref().map_or([0; 2], |m| m.size);
        sun.before = Some((self.target(), whole));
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
        let Some((game, [w, h])) = sun.before.take() else {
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
            (self.bind_frame)(READ, game);
            (self.bind_frame)(DRAW, game);
            glViewport(0, 0, w, h);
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
    pub fn picture(
        &self,
        handle: Handle,
        bytes: u64,
        size: [u32; 2],
        kind: Kind,
    ) -> Result<Picture, String> {
        let inside = match kind {
            Kind::Color => RGBA8,
            Kind::Distance => R32F,
            Kind::Numbers => RGBA32F,
        };
        let size = size.map(|n| n as i32);
        let (mut memory, mut texture, mut frame) = (0, 0, 0);
        let (bound, read) = (get(TEXTURE_BINDING), get(READ_BINDING));
        // SAFETY: the handle, byte count and size describe one exported picture.
        let status = unsafe {
            (self.create_memory)(1, &mut memory);
            (self.memory_setting)(memory, DEDICATED, &1);
            (self.import_memory)(memory, bytes, OPAQUE, handle);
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
        let game = self.target();
        // SAFETY: both frames are at least this size, and everything is put back.
        unsafe {
            glPushAttrib(SCISSOR_BIT);
            glDisable(SCISSOR);
            (self.bind_frame)(READ, from);
            (self.bind_frame)(DRAW, to);
            (self.blit)(0, 0, w, h, 0, h, w, 0, COLOR_BIT, NEAREST);
            (self.bind_frame)(READ, game);
            (self.bind_frame)(DRAW, game);
            glPopAttrib();
        }
    }
    /// The game says which picture it draws into, or `None` if that could be any.
    /// Asking OpenGL makes the game wait until its driver has done everything it
    /// was told so far, which takes longer than all of Kestrel's own work.
    pub fn draws_into(&self, frame: Option<u32>) {
        self.known.set(frame);
    }
    fn target(&self) -> u32 {
        self.known.get().unwrap_or_else(|| get(DRAW_BINDING))
    }
    /// Keep a copy of what the game has drawn.
    pub fn keep(&self, to: &Picture) {
        self.copy(self.target(), to.frame, to.size);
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
    /// Wait for the finished picture and put it where the game is drawing.
    /// That is work for `part`.
    pub fn take_back(&self, from: &Picture, done: Option<u32>, part: Part) {
        self.wait(done, &[from.texture]);
        self.mark(Some(part));
        self.copy(from.frame, self.target(), from.size);
    }
    /// Until Kestrel's part is done. Without a signal it is by now.
    fn wait(&self, done: Option<u32>, all: &[u32]) {
        if let (Some(s), Some(done)) = (&self.signals, done) {
            let layouts = vec![TO_DRAW; all.len()];
            // SAFETY: as many layouts as textures.
            unsafe {
                (s.wait)(
                    done,
                    0,
                    std::ptr::null(),
                    all.len() as u32,
                    all.as_ptr(),
                    layouts.as_ptr(),
                );
            }
        }
    }
    pub fn finish(&self) {
        // SAFETY: no conditions.
        unsafe { glFinish() };
    }
}
