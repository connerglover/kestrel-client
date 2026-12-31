//! Draws Minecraft's own picture of its blocks inside the game's OpenGL.
//!
//! The same picture as `plain.rs`, without a second device: nothing is handed over,
//! nobody waits, and the blocks go straight into the game's picture and depth. That
//! file remains for the far view and for drivers without OpenGL 4.5.
use crate::{
    block::Block,
    gl::find,
    pages::PAGE,
    plain::{CORNER, Meshes, QUAD, Sight},
};
use std::ffi::{CStr, c_char, c_void};

macro_rules! calls {
    ($($field:ident $name:literal ($($arg:ty),*) $(-> $out:ty)?;)*) => {
        struct Calls { $($field: unsafe extern "system" fn($($arg),*) $(-> $out)?,)* }
        impl Calls {
            fn load() -> Result<Self, String> {
                Ok(Self { $($field: {
                    let p = find($name)?;
                    // SAFETY: the types are the ones OpenGL 4.5 documents.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn($($arg),*) $(-> $out)?>(p) }
                },)* })
            }
        }
    };
}
calls! {
    create_shader c"glCreateShader" (u32) -> u32;
    source c"glShaderSource" (u32, i32, *const *const c_char, *const i32);
    compile c"glCompileShader" (u32);
    delete_shader c"glDeleteShader" (u32);
    create_program c"glCreateProgram" () -> u32;
    attach c"glAttachShader" (u32, u32);
    link c"glLinkProgram" (u32);
    program_number c"glGetProgramiv" (u32, u32, *mut i32);
    use_program c"glUseProgram" (u32);
    set_numbers c"glProgramUniform4fv" (u32, i32, i32, *const f32);
    set_place c"glProgramUniform3i" (u32, i32, i32, i32, i32);
    create_buffers c"glCreateBuffers" (i32, *mut u32);
    delete_buffers c"glDeleteBuffers" (i32, *const u32);
    room c"glNamedBufferStorage" (u32, isize, *const c_void, u32);
    replace c"glNamedBufferData" (u32, isize, *const c_void, u32);
    write c"glNamedBufferSubData" (u32, isize, isize, *const c_void);
    bind_buffer c"glBindBuffer" (u32, u32);
    create_arrays c"glCreateVertexArrays" (i32, *mut u32);
    delete_arrays c"glDeleteVertexArrays" (i32, *const u32);
    bind_array c"glBindVertexArray" (u32);
    array_buffer c"glVertexArrayVertexBuffer" (u32, u32, u32, isize, i32);
    array_corners c"glVertexArrayElementBuffer" (u32, u32);
    array_on c"glEnableVertexArrayAttrib" (u32, u32);
    array_format c"glVertexArrayAttribFormat" (u32, u32, i32, u32, u8, u32);
    array_whole c"glVertexArrayAttribIFormat" (u32, u32, i32, u32, u32);
    array_from c"glVertexArrayAttribBinding" (u32, u32, u32);
    array_each c"glVertexArrayBindingDivisor" (u32, u32, u32);
    draw c"glMultiDrawElementsIndirect" (u32, u32, *const c_void, i32, i32);
    create_samplers c"glCreateSamplers" (i32, *mut u32);
    sampler_setting c"glSamplerParameteri" (u32, u32, i32);
    bind_sampler c"glBindSampler" (u32, u32);
    bind_texture c"glBindTextureUnit" (u32, u32);
    blend c"glBlendFuncSeparate" (u32, u32, u32, u32);
}

/// The steps of `plain.wgsl`, for OpenGL's own way to count depth and rows.
const VERTEX: &str = "#version 450
uniform vec4 all[11];
uniform ivec3 feet;
layout(location = 0) in vec3 at;
layout(location = 1) in vec4 color;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec2 light;
layout(location = 4) in ivec3 section;
out vec4 tint;
out vec2 on;
out vec2 lamp;
out vec3 eye;
void main() {
  // The game stretches every section a little, so that no gaps show.
  vec3 p = vec3(section - feet) - all[10].xyz + (at - 8.0) * 1.000001 + 8.0;
  vec4 e = mat4(all[0], all[1], all[2], all[3]) * vec4(p, 1.0);
  gl_Position = mat4(all[4], all[5], all[6], all[7]) * e;
  tint = color;
  on = uv;
  lamp = (light + 8.0) / 256.0;
  eye = e.xyz;
}";
const FRAGMENT: &str = "
uniform vec4 all[11];
layout(binding = 6) uniform sampler2D sheet;
layout(binding = 7) uniform sampler2D lights;
in vec4 tint;
in vec2 on;
in vec2 lamp;
in vec3 eye;
out vec4 color;
void main() {
  vec4 seen = (KIND == 2 ? textureLod(sheet, on, 0.0) : texture(sheet, on)) * tint * textureLod(lights, lamp, 0.0);
  if (KIND != 0 && seen.a <= (KIND == 3 ? 0.1 : 0.5)) discard;
  vec4 fog = all[8];
  vec4 range = all[9];
  float away = mix(abs(eye.z), length(eye), range.w);
  float thick = range.z * away;
  float clear = fog.w == 1.0 ? (range.y - away) / (range.y - range.x)
    : fog.w == 2.0 ? exp(-thick) : fog.w == 3.0 ? exp(-thick * thick) : 1.0;
  color = vec4(mix(fog.rgb, seen.rgb, clamp(clear, 0.0, 1.0)), KIND == 3 ? seen.a : 1.0);
}";

/// The game never uses these places for pictures, so nothing has to be put back.
const SHEET: u32 = 6;
const LIGHT: u32 = 7;
const COMMANDS: u32 = 0x8F3F;
const TRIANGLES: u32 = 4;
const WHOLE: u32 = 0x1405;
const STREAM: u32 = 0x88E0;
const WRITABLE: u32 = 0x100;
const GLASS: usize = 3;

struct Program {
    name: u32,
    all: i32,
    feet: i32,
}
/// One large buffer and how its corners are read.
struct Page {
    buffer: u32,
    array: u32,
}
pub struct Ground {
    gl: Calls,
    programs: [Program; 4],
    pages: Vec<Page>,
    meshes: Meshes,
    corners: u32,
    most: u32,
    places: u32,
    list: u32,
    samplers: [u32; 2],
    counts: [[u32; 2]; 2],
}

impl Ground {
    /// Needs the game's OpenGL context on this thread. Nothing if its driver is too old.
    pub fn open() -> Option<Self> {
        if !crate::gl::at_least(4, 5) {
            return None;
        }
        let gl = Calls::load().ok()?;
        let mut programs = Vec::new();
        for kind in 0..4 {
            programs.push(program(&gl, kind)?);
        }
        let mut names = [0; 3];
        let mut samplers = [0; 2];
        // SAFETY: new names, each with room for them.
        unsafe {
            (gl.create_buffers)(3, names.as_mut_ptr());
            (gl.create_samplers)(2, samplers.as_mut_ptr());
            // Smaller, larger, across and down. The sheet mixes its smaller copies.
            const NEAREST: i32 = 0x2600;
            const EVEN: i32 = 0x2601;
            const EDGE: i32 = 0x812F;
            for (sampler, [small, large]) in samplers.iter().zip([[0x2702, NEAREST], [EVEN; 2]]) {
                for (name, value) in [
                    (0x2801, small),
                    (0x2800, large),
                    (0x2802, EDGE),
                    (0x2803, EDGE),
                ] {
                    (gl.sampler_setting)(*sampler, name, value);
                }
            }
        }
        let [corners, places, list] = names;
        let mut all = Self {
            gl,
            programs: programs.try_into().ok()?,
            pages: Vec::new(),
            meshes: Meshes::default(),
            corners,
            most: 0,
            places,
            list,
            samplers,
            counts: [[0; 2]; 2],
        };
        all.fit(1 << 14);
        Some(all)
    }
    fn fit(&mut self, quads: u32) {
        if quads > self.most {
            self.most = quads.next_power_of_two();
            let list: Vec<u32> = (0..self.most)
                .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i))
                .collect();
            const STATIC: u32 = 0x88E4;
            self.fill(self.corners, &list, STATIC);
        }
    }
    fn fill<T>(&self, to: u32, what: &[T], how: u32) {
        let bytes = size_of_val(what) as isize;
        // SAFETY: the buffer is ours, and the driver copies the bytes.
        unsafe { (self.gl.replace)(to, bytes, what.as_ptr().cast(), how) };
    }
    /// Let go of all meshes, since something else draws them.
    pub fn clear(&mut self) {
        self.trim(0);
        self.meshes = Meshes::default();
        self.meshes.clear();
    }
    fn trim(&mut self, pages: usize) {
        for old in self.pages.drain(pages.min(self.pages.len())..) {
            // SAFETY: both are ours. The driver keeps them until the card is done.
            unsafe {
                (self.gl.delete_arrays)(1, &old.array);
                (self.gl.delete_buffers)(1, &old.buffer);
            }
        }
    }
    pub fn feed(&mut self, block: &mut Block) -> Result<(), String> {
        // The game moves the pictures on its sheet itself.
        self.meshes.feed(block, |_, _, _, _| {})?;
        self.trim(self.meshes.pages());
        Ok(())
    }
    pub fn mesh(&mut self, at: [i32; 3], layer: usize, data: &[u8]) {
        let quads = (data.len() as u64 / QUAD) as u32;
        let Some(slot) = self.meshes.put(at, layer, quads) else {
            return;
        };
        self.fit(quads);
        if slot.page == self.pages.len() {
            let page = self.page();
            self.pages.push(page);
        }
        let from = (u64::from(slot.start) * QUAD) as isize;
        let bytes = (u64::from(quads) * QUAD) as isize;
        // SAFETY: `quads` came from the length of `data`, and the page has room there.
        unsafe {
            (self.gl.write)(
                self.pages[slot.page].buffer,
                from,
                bytes,
                data.as_ptr().cast(),
            )
        };
    }
    fn page(&self) -> Page {
        let gl = &self.gl;
        let (mut buffer, mut array) = (0, 0);
        // SAFETY: new names, described the way `CORNER` lays them out.
        unsafe {
            (gl.create_buffers)(1, &mut buffer);
            let bytes = (u64::from(PAGE) * QUAD) as isize;
            (gl.room)(buffer, bytes, std::ptr::null(), WRITABLE);
            (gl.create_arrays)(1, &mut array);
            (gl.array_buffer)(array, 0, buffer, 0, CORNER as i32);
            (gl.array_buffer)(array, 1, self.places, 0, 12);
            (gl.array_each)(array, 1, 1);
            (gl.array_corners)(array, self.corners);
            const FLOAT: u32 = 0x1406;
            const BYTE: u32 = 0x1401;
            const SHORT: u32 = 0x1403;
            const INT: u32 = 0x1404;
            for (i, (many, kind, part, at)) in (0..).zip([
                (3, FLOAT, 0, 0),
                (4, BYTE, 1, 12),
                (2, FLOAT, 0, 16),
                (2, SHORT, 0, 24),
            ]) {
                (gl.array_on)(array, i);
                (gl.array_format)(array, i, many, kind, part, at);
                (gl.array_from)(array, i, 0);
            }
            (gl.array_on)(array, 4);
            (gl.array_whole)(array, 4, 3, INT, 0);
            (gl.array_from)(array, 4, 1);
        }
        Page { buffer, array }
    }
    /// How many draws and quads were in the last frame, and sections in the picture.
    pub fn counts(&self) -> (u32, [u32; 2]) {
        let [solid, clear] = self.counts;
        (self.meshes.shown(), [0, 1].map(|i| solid[i] + clear[i]))
    }

    /// Whether any water or the like is in the picture.
    pub fn clears(&self) -> bool {
        self.meshes.runs[GLASS..4].iter().any(|r| !r.is_empty())
    }

    /// Draw everything but water and the like into the game's picture. `sheet` and
    /// `light` are the game's own pictures.
    pub fn draw(&mut self, sight: &Sight, [sheet, light]: [u32; 2]) {
        if let Some(places) = self.meshes.list() {
            self.fill(self.places, &places, STREAM);
            self.fill(self.list, &self.meshes.draws, STREAM);
            self.counts = [self.meshes.counts(0..GLASS), self.meshes.counts(GLASS..4)];
        }
        let mut all = [0.; 44];
        let rest = sight.rest.iter().chain(&[0.]);
        let numbers = sight.view.as_flattened().iter();
        let numbers = numbers.chain(sight.projection.as_flattened());
        for (to, from) in all.iter_mut().zip(numbers.chain(&sight.fog).chain(rest)) {
            *to = *from;
        }
        let [x, y, z] = sight.feet;
        let gl = &self.gl;
        // SAFETY: the programs have room for exactly these numbers.
        unsafe {
            for p in &self.programs {
                (gl.set_numbers)(p.name, p.all, 11, all.as_ptr());
                (gl.set_place)(p.name, p.feet, x, y, z);
            }
            for (unit, sampler, texture) in [
                (SHEET, self.samplers[0], sheet),
                (LIGHT, self.samplers[1], light),
            ] {
                (gl.bind_sampler)(unit, sampler);
                (gl.bind_texture)(unit, texture);
            }
        }
        self.run(0..GLASS);
    }
    /// Water and the like, over what the game has drawn by now.
    pub fn glass(&self) {
        // SAFETY: afterwards it is what the game set before.
        unsafe {
            // The picture itself stays solid.
            (self.gl.blend)(0x302, 0x303, 1, 0x303);
            self.run(GLASS..4);
            (self.gl.blend)(0x302, 0x303, 1, 0);
        }
    }
    fn run(&self, layers: std::ops::Range<usize>) {
        let gl = &self.gl;
        // SAFETY: the lists only name corners that `mesh` wrote. The game uses none of
        // these three, so they go back to nothing.
        unsafe {
            (gl.bind_buffer)(COMMANDS, self.list);
            for layer in layers {
                let runs = &self.meshes.runs[layer];
                if !runs.is_empty() {
                    (gl.use_program)(self.programs[layer].name);
                }
                for (page, run) in runs {
                    (gl.bind_array)(self.pages[*page].array);
                    let from = run.start as usize * crate::plain::DRAW as usize;
                    let many = (run.end - run.start) as i32;
                    (gl.draw)(
                        TRIANGLES,
                        WHOLE,
                        std::ptr::without_provenance(from),
                        many,
                        0,
                    );
                }
            }
            (gl.bind_array)(0);
            (gl.use_program)(0);
            (gl.bind_buffer)(COMMANDS, 0);
        }
    }
}

fn program(gl: &Calls, kind: usize) -> Option<Program> {
    let fragment = format!("#version 450\n#define KIND {kind}{FRAGMENT}");
    let mut linked = 0;
    // SAFETY: the texts come with their length, and the names end with a zero.
    unsafe {
        let name = (gl.create_program)();
        for (stage, text) in [(0x8B31, VERTEX), (0x8B30, &fragment)] {
            let shader = (gl.create_shader)(stage);
            (gl.source)(shader, 1, &text.as_ptr().cast(), &(text.len() as i32));
            (gl.compile)(shader);
            (gl.attach)(name, shader);
            (gl.delete_shader)(shader);
        }
        (gl.link)(name);
        (gl.program_number)(name, 0x8B82, &mut linked);
        let place: unsafe extern "system" fn(u32, *const c_char) -> i32 =
            std::mem::transmute(find(c"glGetUniformLocation").ok()?);
        let place = |what: &CStr| place(name, what.as_ptr());
        (linked != 0).then(|| Program {
            name,
            all: place(c"all"),
            feet: place(c"feet"),
        })
    }
}
