//! Session-scoped presentation state. Only the trusted transport may apply updates.
//! No world generation, physics or simulated server authority.
#![forbid(unsafe_code)]

pub mod account;
mod blocks;
mod clearance;
pub mod controls;
pub mod desktop;
mod display;
mod exchange;
mod grab;
pub mod host;
pub mod online;
pub mod play;
mod protected;
mod schedule;
mod step;
pub mod surface;
pub mod terrain;
pub mod transport;
pub mod viewport;

use kestrel_protocol::{
    changes::Change,
    column::{Column, Kind},
};
use kestrel_scene::{
    Cells, EDGE, Region,
    lighting::{Light, Section},
    session::{self, Epoch, Scene},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const _: () = assert!(EDGE == 16);
const SECTIONS: usize = 4096;
const COLUMNS: usize = 512;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Wire(kestrel_protocol::Error),
    Closed,
    Timeout,
    Challenge,
    Authorization,
    Phase,
    MissingColumn,
    Capacity,
    Order,
    Coordinates,
    Presentation(session::Error),
}

impl From<kestrel_protocol::Error> for Error {
    fn from(error: kestrel_protocol::Error) -> Self {
        Self::Wire(error)
    }
}

struct Data {
    // A single block change can allocate a section with unknown neighbors.
    received: bool,
    states: Box<[u16; 4096]>,
    light: Box<Cells>,
}

impl Data {
    fn empty() -> Self {
        Self {
            received: false,
            states: Box::new([0; 4096]),
            light: Box::new([0; 4096]),
        }
    }
}

// Renderer cells are XYZ, while protocol sections store X first, then Z, then Y.
fn index([x, y, z]: [usize; 3]) -> usize {
    x + EDGE * (y + EDGE * z)
}

/// Create a new view when the scene epoch or dimension changes. The supervisor
/// supplies the receive sequence, independent of the renderer's submission ID.
pub struct View {
    epoch: Epoch,
    last: Option<u64>,
    submitted: u64,
    biomes: BTreeMap<[i32; 2], [u8; 256]>,
    data: BTreeMap<Region, Data>,
    dirty: BTreeSet<Region>,
    // Last successful scene submission per section, including sections
    // awaiting removal. Never retain history after a successful unload.
    resident: BTreeMap<Region, u64>,
}

impl View {
    pub fn new(epoch: Epoch) -> Self {
        Self {
            epoch,
            last: None,
            submitted: 0,
            biomes: BTreeMap::new(),
            data: BTreeMap::new(),
            dirty: BTreeSet::new(),
            resident: BTreeMap::new(),
        }
    }

    pub fn state(&self, position: [i32; 3]) -> Option<u16> {
        let region = position.map(|v| v.div_euclid(16));
        let local = position.map(|v| v.rem_euclid(16) as usize);
        Some(self.data.get(&region)?.states[index(local)])
    }

    fn submitted_state(&self, position: [i32; 3]) -> Option<(u16, u64)> {
        let region = position.map(|v| v.div_euclid(16));
        let data = self.data.get(&region)?;
        if !self.dirty.is_empty() || !data.received {
            return None;
        }
        let local = position.map(|v| v.rem_euclid(16) as usize);
        Some((data.states[index(local)], *self.resident.get(&region)?))
    }

    pub fn biome(&self, x: i32, z: i32) -> Option<u8> {
        let column = self.biomes.get(&[x.div_euclid(16), z.div_euclid(16)])?;
        Some(column[(z.rem_euclid(16) * 16 + x.rem_euclid(16)) as usize])
    }

    pub fn apply(&mut self, sequence: u64, column: &Column<'_>) -> Result<(), Error> {
        self.apply_columns(sequence, std::slice::from_ref(column))
    }

    // Only one decoded column or a validated bulk with unique coordinates.
    // Check the complete batch before changing either the view or receive order.
    fn apply_columns(&mut self, sequence: u64, columns: &[Column<'_>]) -> Result<(), Error> {
        if self.last.is_some_and(|n| sequence <= n) {
            return Err(Error::Order);
        }
        let mut count = self.biomes.len();
        let mut sections = self.data.len();
        for column in columns {
            let (x, z) = (column.x(), column.z());
            if [x, z].iter().any(|v| v.unsigned_abs() > 1_875_000) {
                return Err(Error::Coordinates);
            }
            let present = self.biomes.contains_key(&[x, z]);
            match (present, column.kind()) {
                (false, Kind::Partial) => return Err(Error::MissingColumn),
                (false, Kind::Full) => count += 1,
                (true, Kind::Unload) => count -= 1,
                _ => (),
            }
            for y in 0..16 {
                let selected = column.mask() & (1 << y) != 0;
                if selected || column.kind() != Kind::Partial {
                    sections -= usize::from(self.data.contains_key(&[x, y, z]));
                    sections += usize::from(selected);
                }
            }
        }
        if count > COLUMNS || sections > SECTIONS {
            return Err(Error::Capacity);
        }
        for column in columns {
            self.install(column);
        }
        self.last = Some(sequence);
        Ok(())
    }

    fn install(&mut self, column: &Column<'_>) {
        let (x, z) = (column.x(), column.z());
        let touched = |y: u8| column.kind() != Kind::Partial || (column.mask() & (1 << y)) != 0;
        if let Some(biomes) = column.biomes() {
            self.biomes.insert([x, z], *biomes);
        } else if column.kind() == Kind::Unload {
            self.biomes.remove(&[x, z]);
        }
        for y in (0..16u8).filter(|&y| touched(y)) {
            let region = [x, i32::from(y), z];
            if let Some(section) = column.section(y) {
                let mut data = Data::empty();
                data.received = true;
                for i in 0..4096 {
                    let cell = section
                        .cell((i % 16) as u8, (i / 16 % 16) as u8, (i / 256) as u8)
                        .expect("validated section coordinate");
                    data.states[i] = cell.state;
                    data.light[i] = cell.sky_light.unwrap_or(0) << 4 | cell.block_light;
                }
                self.data.insert(region, data);
            } else if self.data.remove(&region).is_none() {
                continue;
            }
            // Only retain pending removals for sections actually sent to the renderer.
            if self.data.contains_key(&region) || self.resident.contains_key(&region) {
                self.dirty.insert(region);
            } else {
                self.dirty.remove(&region);
            }
            for axis in 0..3 {
                for delta in [-1, 1] {
                    let mut neighbor = region;
                    neighbor[axis] += delta;
                    if self.data.contains_key(&neighbor) {
                        self.dirty.insert(neighbor);
                    }
                }
            }
        }
    }

    // Protocol 47 changes contain no light data. Preserve the last received
    // nibbles. A newly populated section is dark until a light snapshot arrives.
    fn change(&mut self, sequence: u64, changes: &[Change]) -> Result<(), Error> {
        if self.last.is_some_and(|n| sequence <= n) {
            return Err(Error::Order);
        }
        let mut needed = BTreeSet::new();
        for c in changes {
            let region @ [x, _, z] = c.position.map(|v| v.div_euclid(16));
            if !self.biomes.contains_key(&[x, z]) {
                return Err(Error::MissingColumn);
            }
            if c.state != 0 && !self.data.contains_key(&region) {
                needed.insert(region);
            }
        }
        if self.data.len() + needed.len() > SECTIONS {
            return Err(Error::Capacity);
        }
        for key in needed {
            self.data.insert(key, Data::empty());
        }
        for c in changes {
            let region = c.position.map(|v| v.div_euclid(16));
            if let Some(data) = self.data.get_mut(&region) {
                let i = index(c.position.map(|v| v.rem_euclid(16) as usize));
                if data.states[i] != c.state {
                    data.states[i] = c.state;
                    self.dirty.insert(region);
                }
            }
        }
        self.last = Some(sequence);
        Ok(())
    }

    fn lighting(&self, region: Region) -> Section {
        let center = &self.data[&region];
        Section::from_samples(|xyz| {
            let offset = xyz.map(|v| v.div_euclid(16));
            let data = if offset == [0; 3] {
                center
            } else {
                let neighbor = std::array::from_fn(|i| region[i] + offset[i]);
                let Some(adjacent) = self.data.get(&neighbor) else {
                    return Light::default();
                };
                adjacent
            };
            let sample = data.light[index(xyz.map(|v| v.rem_euclid(16) as usize))];
            Light {
                sky: sample >> 4,
                block: sample & 15,
            }
        })
        .expect("packed sky and block nibbles")
    }

    /// Drain at most budget sections, removing old GPU residents first. The
    /// caller maps complete state IDs to its own materials. Slot 255 must be
    /// a diagnostic color for unmapped states. Never truncate IDs to bytes.
    pub fn publish(
        &mut self,
        scene: &mut Scene,
        budget: usize,
        material: impl Fn(u16) -> Option<u8>,
    ) -> Result<Progress, Error> {
        if !scene.is_current(&self.epoch) {
            return Err(Error::Presentation(session::Error::WrongSession));
        }
        let mut progress = Progress::default();
        let removals = self
            .dirty
            .iter()
            .filter(|key| !self.data.contains_key(*key));
        let updates = self.dirty.iter().filter(|key| self.data.contains_key(*key));
        let work: Vec<_> = removals.chain(updates).take(budget).copied().collect();
        for region in work {
            let next = self.submitted.checked_add(1).ok_or(Error::Order)?;
            let (cells, light) = if let Some(data) = self.data.get(&region) {
                let cells = std::array::from_fn(|i| match data.states[i] {
                    0 => 0,
                    state => match material(state) {
                        Some(slot @ 1..=254) => slot,
                        _ => {
                            progress.unmapped_cells += 1;
                            255
                        }
                    },
                });
                (Some(Arc::new(cells)), Some(Arc::new(self.lighting(region))))
            } else {
                (None, None)
            };
            scene
                .update_lit(&self.epoch, next, region, cells, light)
                .map_err(Error::Presentation)?;
            if self.data.contains_key(&region) {
                self.resident.insert(region, next);
            } else {
                self.resident.remove(&region);
            }
            self.submitted = next;
            self.dirty.remove(&region);
            progress.sent += 1;
        }
        progress.pending = self.dirty.len();
        Ok(progress)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub unsupported_objects: usize,
    pub unmapped_objects: usize,
    pub sent: usize,
    pub pending: usize,
    pub unmapped_cells: usize,
}
