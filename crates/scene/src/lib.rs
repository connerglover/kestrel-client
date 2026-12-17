//! Device-sharing 3D renderer. The host owns the world, camera and presentation.
#![forbid(unsafe_code)]

pub const EDGE: usize = 16;
pub type Region = [i32; 3];
/// x + EDGE * (y + EDGE * z), zero denotes empty space.
pub type Cells = [u8; EDGE * EDGE * EDGE];
pub type Palette = [[u8; 4]; 256];

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    // Each byte holds a local coordinate 0..=16 and the corresponding
    // normal component biased by 1. Keep in sync with solid.wgsl.
    packed: [u8; 3],
    pub material: u8,
    pub color: [u8; 4],
}
const _: () = assert!(EDGE < 32 && size_of::<Vertex>() == 8);

impl Vertex {
    pub fn position(&self) -> [u8; 3] {
        self.packed.map(|v| v & 31)
    }
    pub fn normal(&self) -> [i8; 3] {
        self.packed.map(|v| (v >> 5) as i8 - 1)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

impl Mesh {
    /// Size including the region coordinate and four-byte mapping alignment.
    pub fn upload_bytes(&self) -> u64 {
        if self.indices.is_empty() {
            return 0;
        }
        (size_of::<Region>()
            + std::mem::size_of_val(self.vertices.as_slice())
            + std::mem::size_of_val(self.indices.as_slice()))
        .next_multiple_of(4) as u64
    }
}

mod animation;
pub mod cache;
pub mod gpu;
pub mod material;
pub mod mesh;
pub mod pacing;
pub mod session;
pub mod stream;
