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
    // normal component biased by 1. Bit 7 of X marks a lighting byte in
    // color[3]. Material alpha comes from textures. Keep in sync with solid.wgsl.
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
        self.packed.map(|v| ((v >> 5) & 3) as i8 - 1)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    /// A regular mesh uses one local index range. Dense cutouts can exceed
    /// 65,536 vertices. Each additional page of quad indices starts again at
    /// zero, relative to the next page of vertices.
    pub indices: Vec<u16>,
    /// Unit faces, each holding a cell coordinate, outward normal and tint.
    /// The renderer expands each instance to two triangles in the vertex shader.
    pub blended: Vec<Vertex>,
}

impl Mesh {
    pub const PAGE_VERTICES: usize = u16::MAX as usize + 1;
    pub const PAGE_INDICES: usize = Self::PAGE_VERTICES / 4 * 6;

    /// Size including the region coordinate and four-byte mapping alignment.
    pub fn upload_bytes(&self) -> u64 {
        if self.indices.is_empty() && self.blended.is_empty() {
            return 0;
        }
        (size_of::<Region>()
            + std::mem::size_of_val(self.blended.as_slice())
            + std::mem::size_of_val(self.vertices.as_slice())
            + std::mem::size_of_val(self.indices.as_slice()))
        .next_multiple_of(4) as u64
    }
}

mod animation;
pub mod cache;
pub mod gpu;
pub mod lighting;
pub mod material;
pub mod mesh;
pub mod pacing;
pub mod readback;
pub mod session;
pub mod shader;
pub mod stream;
