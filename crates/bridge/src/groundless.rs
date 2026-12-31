//! In a game that draws with wgpu itself there is no OpenGL to draw the ground with. Takes the
//! place of `ground.rs`, and is never there.
use crate::{block::Block, plain::Sight};

pub enum Ground {}
impl Ground {
    pub fn open() -> Option<Self> {
        None
    }
    pub fn clear(&mut self) {
        match *self {}
    }
    pub fn feed(&mut self, _block: &mut Block) -> Result<(), String> {
        match *self {}
    }
    pub fn mesh(&mut self, _at: [i32; 3], _layer: usize, _data: &[u8]) {
        match *self {}
    }
    pub fn counts(&self) -> (u32, [u32; 2]) {
        match *self {}
    }
    pub fn clears(&self) -> bool {
        match *self {}
    }
    pub fn draw(&mut self, _sight: &Sight, _pictures: [u32; 2]) {
        match *self {}
    }
    pub fn glass(&self) {
        match *self {}
    }
}
