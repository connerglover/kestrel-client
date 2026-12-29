//! Room for meshes in a few large buffers. What shares a buffer can be drawn in
//! one go.
use std::ops::Range;
use wgpu as g;

/// Quads in one buffer. A section of the world never has more.
const PAGE: u32 = 1 << 18;

struct Page {
    buffer: g::Buffer,
    /// In order.
    free: Vec<Range<u32>>,
}
fn take(free: &mut Vec<Range<u32>>, size: u32) -> Option<u32> {
    let i = free.iter().position(|r| r.end - r.start >= size)?;
    let start = free[i].start;
    free[i].start += size;
    if free[i].is_empty() {
        free.remove(i);
    }
    Some(start)
}
fn give(free: &mut Vec<Range<u32>>, back: Range<u32>) {
    let i = free.partition_point(|r| r.start < back.start);
    free.insert(i, back);
    if i + 1 < free.len() && free[i].end == free[i + 1].start {
        free[i].end = free.remove(i + 1).end;
    }
    if i > 0 && free[i - 1].end == free[i].start {
        free[i - 1].end = free.remove(i).end;
    }
}
/// Where a mesh is, counted in quads.
#[derive(Clone, Copy)]
pub struct Slot {
    pub page: usize,
    pub start: u32,
    pub quads: u32,
}

pub struct Pages {
    device: g::Device,
    queue: g::Queue,
    /// Bytes of a quad.
    quad: u64,
    usage: g::BufferUsages,
    pages: Vec<Page>,
}
impl Pages {
    pub fn new(device: &g::Device, queue: &g::Queue, quad: u64, usage: g::BufferUsages) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            quad,
            usage: usage | g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
            pages: Vec::new(),
        }
    }
    /// None if there is nothing in it or far too much.
    pub fn put(&mut self, data: &[u8]) -> Option<Slot> {
        let quads = u32::try_from(data.len() as u64 / self.quad).ok()?;
        if quads == 0 || quads > PAGE {
            return None;
        }
        let mut found = (0..)
            .zip(&mut self.pages)
            .find_map(|(i, p)| Some((i, take(&mut p.free, quads)?)));
        if found.is_none() {
            self.pages.push(Page {
                buffer: self.device.create_buffer(&g::BufferDescriptor {
                    label: Some("page"),
                    size: u64::from(PAGE) * self.quad,
                    usage: self.usage,
                    mapped_at_creation: false,
                }),
                free: std::iter::once(quads..PAGE).collect(),
            });
            found = Some((self.pages.len() - 1, 0));
        }
        let (page, start) = found?;
        // Frames that still use the old mesh were sent before this is written.
        let bytes = &data[..(u64::from(quads) * self.quad) as usize];
        self.queue
            .write_buffer(self.buffer(page), u64::from(start) * self.quad, bytes);
        Some(Slot { page, start, quads })
    }
    pub fn drop(&mut self, s: Slot) {
        give(&mut self.pages[s.page].free, s.start..s.start + s.quads);
    }
    pub fn clear(&mut self) {
        for page in &mut self.pages {
            page.free = std::iter::once(0..PAGE).collect();
        }
        // Far less may be needed from here on.
        self.pages.truncate(1);
    }
    pub fn buffer(&self, page: usize) -> &g::Buffer {
        &self.pages[page].buffer
    }
    pub fn count(&self) -> usize {
        self.pages.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_used_again() {
        let mut free: Vec<_> = std::iter::once(0..100).collect();
        let [a, b, c] = [30, 30, 40].map(|n| take(&mut free, n));
        assert_eq!([a, b, c], [Some(0), Some(30), Some(60)]);
        assert!(free.is_empty() && take(&mut free, 1).is_none());
        give(&mut free, 60..100);
        give(&mut free, 0..30);
        assert_eq!(free, [0..30, 60..100]);
        assert_eq!(take(&mut free, 35), Some(60));
        give(&mut free, 60..95);
        give(&mut free, 30..60);
        assert_eq!(free.len(), 1, "Neighbors become one again");
        assert_eq!(free[0], 0..100);
    }
}
