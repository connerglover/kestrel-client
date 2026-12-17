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
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [u8; 4],
}

#[derive(Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

pub mod cache;
pub mod gpu;
pub mod mesh;
pub mod stream;
