//! Shapes for graphics cards that trace rays themselves. The host adds the same
//! meshes that it draws, and the card sorts them so rays find them quickly.
use wgpu as g;

/// What a ray needs to know about four corners. `rays.wgsl` reads the same.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    pub tile: u32,
    pub color: u32,
    pub normal: u32,
    pub level: u32,
    pub corners: [u32; 4],
}
impl Quad {
    /// `sway` is 0 for what stands still, 1 for plants and 2 for leaves. It is
    /// negative where the picture runs against the side.
    #[must_use]
    pub fn swaying(mut self, sway: i32) -> Self {
        self.normal |= (sway as i8 as u8 as u32) << 24;
        self
    }
    /// Light goes through and takes on the color.
    #[must_use]
    pub fn clear(mut self) -> Self {
        self.normal |= 0x40 << 24;
        self
    }
    /// `glow` as in `materials.json`. Places on the tile go from 0 to 1.
    pub fn new(
        tile: u32,
        glow: f32,
        color: [f32; 3],
        normal: [f32; 3],
        level: [f32; 2],
        corners: [[f32; 2]; 4],
    ) -> Self {
        let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
        let signed = |v: f32| u32::from((v.clamp(-1., 1.) * 127.).round() as i8 as u8);
        let pack = |list: &[u32]| list.iter().rev().fold(0, |all, b| all << 8 | b);
        let half = |v: f32| (v.clamp(0., 1.) * 65535.).round() as u32;
        Self {
            tile: tile & 0xff_ffff | byte(glow / crate::matter::BRIGHTEST) << 24,
            color: pack(&color.map(byte)),
            normal: pack(&normal.map(signed)),
            level: pack(&level.map(byte)),
            corners: corners.map(|[u, v]| half(u) | half(v) << 16),
        }
    }
}

/// Everything rays can hit, ready for one frame.
#[derive(Clone, Debug)]
pub struct Rays {
    pub(crate) shapes: g::Tlas,
    pub(crate) quads: g::Buffer,
}
impl Rays {
    /// Nothing at all, for when a host has no shapes.
    pub(crate) fn none(device: &g::Device, queue: &g::Queue) -> Self {
        let shapes = tlas(device, 1);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.build_acceleration_structures([], [&shapes]);
        queue.submit([encoder.finish()]);
        Self {
            shapes,
            quads: quads(device, PAGE),
        }
    }
}

/// Quads are handed out in pages, since a shape can only carry a small number.
const PAGE: u32 = 64;
/// Shapes to sort in one frame. More of them wait for the next.
const BUILDS: usize = 160;

struct Shape {
    blas: g::Blas,
    size: g::BlasTriangleGeometrySizeDescriptor,
    vertices: g::Buffer,
    /// Its first corner in there.
    base: u32,
    stride: u64,
    pages: [u32; 2],
    built: bool,
    kind: Kind,
}
/// Which rays can hit a shape. `rays.wgsl` has the same numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Solid = 1,
    /// Glass and ice, which only color the light.
    Clear = 2,
    /// Bright, but without a shadow.
    Fire = 4,
}
pub struct Tracer {
    device: g::Device,
    queue: g::Queue,
    shapes: Vec<Option<([i32; 3], Shape)>>,
    quads: g::Buffer,
    /// Free pages as first page and count, in order.
    free: Vec<[u32; 2]>,
    pages: u32,
    tlas: g::Tlas,
    room: u32,
    /// Where the last frame started and whether anything changed since.
    last: Option<[i32; 2]>,
}

fn tlas(device: &g::Device, room: u32) -> g::Tlas {
    device.create_tlas(&g::CreateTlasDescriptor {
        label: Some("shapes"),
        max_instances: room,
        flags: g::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: g::AccelerationStructureUpdateMode::Build,
    })
}
fn quads(device: &g::Device, count: u32) -> g::Buffer {
    device.create_buffer(&g::BufferDescriptor {
        label: Some("quads"),
        size: u64::from(count) * size_of::<Quad>() as u64,
        usage: g::BufferUsages::STORAGE | g::BufferUsages::COPY_DST | g::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// A shape's place in the list.
pub type Id = usize;

impl Tracer {
    /// None if this card can't.
    pub fn new(device: &g::Device, queue: &g::Queue) -> Option<Self> {
        device.features().contains(crate::RAYS).then(|| Self {
            device: device.clone(),
            queue: queue.clone(),
            shapes: Vec::new(),
            quads: quads(device, 4096 * PAGE),
            free: vec![[0, 4096]],
            pages: 4096,
            tlas: tlas(device, 4096),
            room: 4096,
            last: None,
        })
    }

    fn pages(&mut self, count: u32) -> Option<u32> {
        loop {
            if let Some(i) = self.free.iter().position(|f| f[1] >= count) {
                let [first, left] = self.free[i];
                if left == count {
                    self.free.remove(i);
                } else {
                    self.free[i] = [first + count, left - count];
                }
                return Some(first);
            }
            let more = self.pages * 2;
            let bytes = u64::from(more * PAGE) * size_of::<Quad>() as u64;
            if bytes > self.device.limits().max_storage_buffer_binding_size {
                return None;
            }
            let new = quads(&self.device, more * PAGE);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&self.quads, 0, &new, 0, self.quads.size());
            self.queue.submit([encoder.finish()]);
            self.quads = new;
            self.give_back([self.pages, self.pages]);
            self.pages = more;
        }
    }
    fn give_back(&mut self, part: [u32; 2]) {
        let i = self.free.partition_point(|f| f[0] < part[0]);
        self.free.insert(i, part);
        // Neighbors become one again.
        if i + 1 < self.free.len() && part[0] + part[1] == self.free[i + 1][0] {
            self.free[i][1] += self.free.remove(i + 1)[1];
        }
        if i > 0 && self.free[i - 1][0] + self.free[i - 1][1] == part[0] {
            self.free[i - 1][1] += self.free.remove(i)[1];
        }
    }

    /// Add a mesh that draws every four corners as the triangles 0 1 2 and
    /// 0 2 3. Positions come first in each vertex, `corner` is where it starts
    /// in the world, `base` its first vertex in the buffer, which needs
    /// `BLAS_INPUT`. None if there is no room.
    pub fn add(
        &mut self,
        corner: [i32; 3],
        (vertices, base): (&g::Buffer, u32),
        stride: u64,
        list: &[Quad],
        holes: bool,
        kind: Kind,
    ) -> Option<Id> {
        if list.is_empty() {
            return None;
        }
        let count = list.len() as u32;
        let pages = count.div_ceil(PAGE);
        let first = self.pages(pages)?;
        let start = u64::from(first * PAGE) * size_of::<Quad>() as u64;
        self.queue
            .write_buffer(&self.quads, start, bytemuck::cast_slice(list));
        let size = g::BlasTriangleGeometrySizeDescriptor {
            vertex_format: g::VertexFormat::Float32x3,
            vertex_count: count * 4,
            index_format: Some(g::IndexFormat::Uint32),
            index_count: Some(count * 6),
            flags: if holes || kind != Kind::Solid {
                g::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION
            } else {
                g::AccelerationStructureGeometryFlags::OPAQUE
            },
        };
        let blas = self.device.create_blas(
            &g::CreateBlasDescriptor {
                label: Some("section"),
                flags: g::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: g::AccelerationStructureUpdateMode::Build,
            },
            g::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        let shape = Shape {
            blas,
            size,
            vertices: vertices.clone(),
            base,
            stride,
            pages: [first, pages],
            built: false,
            kind,
        };
        self.last = None;
        let empty = self.shapes.iter().position(Option::is_none);
        let id = empty.unwrap_or_else(|| {
            self.shapes.push(None);
            self.shapes.len() - 1
        });
        self.shapes[id] = Some((corner, shape));
        Some(id)
    }
    pub fn remove(&mut self, id: Id) {
        if let Some((_, shape)) = self.shapes.get_mut(id).and_then(Option::take) {
            self.give_back(shape.pages);
            self.last = None;
        }
    }

    /// Sort what is new. `indices` holds the triangles that all meshes share,
    /// and `origin` is where the loaded part of the world starts.
    pub fn ready(
        &mut self,
        encoder: &mut g::CommandEncoder,
        indices: &g::Buffer,
        origin: [i32; 2],
    ) -> Rays {
        if self.last != Some(origin) {
            let mut new = Vec::new();
            let mut waiting = false;
            for (i, slot) in self.shapes.iter_mut().enumerate() {
                let Some((_, shape)) = slot.as_mut().filter(|s| !s.1.built) else {
                    continue;
                };
                if new.len() == BUILDS {
                    waiting = true;
                    break;
                }
                shape.built = true;
                new.push(i);
            }
            let new = new.iter().filter_map(|&i| self.shapes[i].as_ref());
            let new: Vec<_> = new.map(|s| &s.1).collect();
            let entries: Vec<_> = new
                .iter()
                .map(|s| g::BlasBuildEntry {
                    blas: &s.blas,
                    geometry: g::BlasGeometries::TriangleGeometries(vec![
                        g::BlasTriangleGeometry {
                            size: &s.size,
                            vertex_buffer: &s.vertices,
                            first_vertex: s.base,
                            vertex_stride: s.stride,
                            index_buffer: Some(indices),
                            first_index: Some(0),
                            transform_buffer: None,
                            transform_buffer_offset: None,
                        },
                    ]),
                })
                .collect();
            let built = || self.shapes.iter().flatten().filter(|s| s.1.built);
            let wanted = built().count() as u32;
            if wanted > self.room {
                self.room = wanted.next_power_of_two();
                self.tlas = tlas(&self.device, self.room);
            }
            let mut list = built().map(|(at, shape)| {
                let [x, y, z] = [at[0] - origin[0], at[1], at[2] - origin[1]].map(|v| v as f32);
                let place = [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z];
                g::TlasInstance::new(
                    &shape.blas,
                    place,
                    shape.pages[0],
                    shape.kind as u8,
                    0,
                    g::AccelerationStructureInstanceFlags::empty(),
                )
            });
            for i in 0..self.room as usize {
                // Ask for a place only if it changes from or to something.
                let next = list.next();
                if next.is_none() && self.tlas.get()[i].is_none() {
                    break;
                }
                self.tlas[i] = next;
            }
            encoder.build_acceleration_structures(&entries, [&self.tlas]);
            self.last = (!waiting).then_some(origin);
        }
        Rays {
            shapes: self.tlas.clone(),
            quads: self.quads.clone(),
        }
    }
}
