//! Immutable region snapshots with bounded asynchronous seam updates.
//! Consume outputs in order. Remove resident GPU data on a successful remove
//! and clear all downstream data on reset, including any unconsumed outputs.

use crate::{
    Cells, EDGE, Palette, Region,
    material::Coverage,
    stream::{Job, Ready, Stream, SubmitError},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

const MAX_REGIONS: usize = 16_384;
// Full mesh buffers can be much larger than a cell snapshot. Only capture
// neighbor references and build meshes for a small window of the dirty list.
const WINDOW: usize = 8;

pub struct Cache {
    coverage: Coverage,
    capacity: usize,
    stream: Stream,
    regions: HashMap<Region, Resident>,
    dirty: BTreeMap<u64, Region>,
    submitted: usize,
    revision: u64,
}

struct Resident {
    cells: Arc<Cells>,
    lighting: Option<Arc<crate::lighting::Section>>,
    work: Work,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    Clean,
    Dirty(u64),
    Submitted(u64),
}

fn adjacent(mut region: Region, side: usize) -> Option<Region> {
    let axis = side / 2;
    region[axis] = region[axis].checked_add(if side & 1 == 0 { -1 } else { 1 })?;
    Some(region)
}

// Same-material translucent neighbors suppress their common interface.
fn boundary_changed(
    before: Option<&Cells>,
    after: Option<&Cells>,
    side: usize,
    coverage: Coverage,
) -> bool {
    const STRIDE: [usize; 3] = [1, EDGE, EDGE * EDGE];
    let axis = side / 2;
    let base = (side & 1) * (EDGE - 1) * STRIDE[axis];
    for row in 0..EDGE {
        let start = base + row * STRIDE[(axis + 1) % 3];
        for col in 0..EDGE {
            let index = start + col * STRIDE[(axis + 2) % 3];
            let seam = |c: &Cells| match c[index] {
                id if coverage.blended(id) => u16::from(id),
                0 => 0,
                id if coverage.contains(id) => 0,
                _ => 256,
            };
            if before.map_or(0, seam) != after.map_or(0, seam) {
                return true;
            }
        }
    }
    false
}

impl Cache {
    /// Capacity counts resident regions, including empty snapshots, and is
    /// capped at 16,384. A full cache still accepts changes to existing regions.
    pub fn new(capacity: usize, palette: Palette) -> Self {
        Self {
            coverage: Coverage::default(),
            capacity: capacity.min(MAX_REGIONS),
            stream: Stream::new(WINDOW, palette),
            regions: HashMap::new(),
            dirty: BTreeMap::new(),
            submitted: 0,
            revision: 0,
        }
    }

    /// Full rejects a new region without changing the cache. If the worker
    /// stops, changes remain dirty and the caller should rebuild the cache.
    pub fn insert(&mut self, region: Region, cells: Arc<Cells>) -> Result<(), SubmitError> {
        self.insert_lit(region, cells, None)
    }

    /// Replace geometry and lighting as a single snapshot. The host submits
    /// each section with changed halo samples, even if its cells are unchanged.
    pub fn insert_lit(
        &mut self,
        region: Region,
        cells: Arc<Cells>,
        lighting: Option<Arc<crate::lighting::Section>>,
    ) -> Result<(), SubmitError> {
        let before = if let Some(resident) = self.regions.get_mut(&region) {
            if resident.cells == cells && resident.lighting == lighting {
                return self.schedule();
            }
            resident.lighting = lighting;
            Some(std::mem::replace(&mut resident.cells, cells.clone()))
        } else {
            if self.regions.len() >= self.capacity {
                return Err(SubmitError::Full);
            }
            self.regions.insert(
                region,
                Resident {
                    cells: cells.clone(),
                    lighting,
                    work: Work::Clean,
                },
            );
            None
        };
        self.invalidate(region);
        self.update_seams(region, before.as_deref(), Some(&cells));
        self.schedule()
    }

    pub fn remove(&mut self, region: Region) -> bool {
        let Some(old) = self.regions.remove(&region) else {
            return false;
        };
        match old.work {
            Work::Dirty(ticket) => {
                self.dirty.remove(&ticket);
            }
            Work::Submitted(revision) => self.cancel(region, revision),
            Work::Clean => {}
        }
        self.update_seams(region, Some(&old.cells), None);
        // A failed submit leaves the dirty entry intact for the next poll.
        let _ = self.schedule();
        true
    }

    pub fn reset(&mut self) {
        self.coverage = Coverage::default();
        self.stream.reset();
        self.regions.clear();
        self.dirty.clear();
        self.submitted = 0;
        self.revision = 0;
    }

    /// Unique regions awaiting a result, including deferred and unread work.
    pub fn pending(&self) -> usize {
        self.dirty.len() + self.submitted
    }

    pub(crate) fn pending_in(&self, visible: impl Fn(Region) -> bool) -> bool {
        self.pending() != 0
            && self
                .regions
                .iter()
                .any(|(&region, resident)| resident.work != Work::Clean && visible(region))
    }

    /// Polling also advances the bounded submission window.
    pub fn try_recv(&mut self) -> Option<Ready> {
        self.try_recv_if(|_| true)
    }

    /// A snapshot can invalidate its own geometry and up to six seam neighbors.
    /// Old surfaces must disappear even if their replacements are backlogged.
    pub(crate) fn invalidated(&self, region: Region) -> impl Iterator<Item = Region> + '_ {
        std::iter::once(region)
            .chain((0..6).filter_map(move |i| adjacent(region, i)))
            .filter(|r| {
                self.regions
                    .get(r)
                    .is_none_or(|resident| resident.work != Work::Clean)
            })
    }

    pub(crate) fn set_coverage(&mut self, next: Coverage) -> bool {
        if self.coverage == next {
            return false;
        }
        self.coverage = next;
        self.rebuild();
        true
    }

    /// A replacement GPU has no resident data. Keep the last trusted snapshots
    /// and remesh without waiting for the host to send them all again.
    pub(crate) fn rebuild(&mut self) {
        self.stream.reset_with(self.coverage);
        self.dirty.clear();
        self.submitted = 0;
        for (&region, resident) in &mut self.regions {
            self.revision = self
                .revision
                .checked_add(1)
                .expect("revision space exhausted");
            resident.work = Work::Dirty(self.revision);
            self.dirty.insert(self.revision, region);
        }
    }

    pub(crate) fn retry(&mut self, region: Region) {
        self.invalidate(region);
    }

    pub(crate) fn try_recv_if(&mut self, accept: impl FnMut(&Ready) -> bool) -> Option<Ready> {
        if self.submitted == 0 && !self.dirty.is_empty() {
            self.schedule().ok()?;
        }
        let result = self.stream.try_recv_if(accept)?;
        let resident = self.regions.get_mut(&result.region)?;
        if resident.work != Work::Submitted(result.revision) {
            return None;
        }
        resident.work = Work::Clean;
        self.submitted -= 1;
        let _ = self.schedule();
        Some(result)
    }

    fn update_seams(&mut self, region: Region, before: Option<&Cells>, after: Option<&Cells>) {
        for side in 0..6 {
            if let Some(other) = adjacent(region, side)
                && self.regions.contains_key(&other)
                && boundary_changed(before, after, side, self.coverage)
            {
                self.invalidate(other);
            }
        }
    }

    fn cancel(&mut self, region: Region, revision: u64) {
        let canceled = self.stream.unload(region, revision);
        debug_assert!(canceled);
        self.submitted -= 1;
    }

    fn invalidate(&mut self, region: Region) {
        match self.regions[&region].work {
            Work::Dirty(_) => return, // Still waiting. Capture the latest cells at dispatch.
            Work::Submitted(revision) => self.cancel(region, revision),
            Work::Clean => {}
        }
        self.revision = self
            .revision
            .checked_add(1)
            .expect("revision space exhausted");
        self.regions.get_mut(&region).unwrap().work = Work::Dirty(self.revision);
        self.dirty.insert(self.revision, region);
    }

    fn schedule(&mut self) -> Result<(), SubmitError> {
        // Take tickets strictly in order. Canceling uses the original submitted
        // revision so the stream watermark can never overtake a deferred ticket.
        while self.submitted < WINDOW
            && let Some((&revision, &region)) = self.dirty.first_key_value()
        {
            let neighbors = std::array::from_fn(|side| {
                let other = adjacent(region, side)?;
                Some(self.regions.get(&other)?.cells.clone())
            });
            let resident = self.regions.get_mut(&region).unwrap();
            self.stream.submit(Job {
                region,
                revision,
                cells: resident.cells.clone(),
                lighting: resident.lighting.clone(),
                neighbors,
            })?;
            resident.work = Work::Submitted(revision);
            self.dirty.pop_first();
            self.submitted += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        thread,
        time::{Duration, Instant},
    };

    const PALETTE: Palette = [[210, 120, 80, 255]; 256];
    const CENTER: Region = [-2, -3, -4];

    fn filled(id: u8) -> Arc<Cells> {
        Arc::new([id; EDGE * EDGE * EDGE])
    }

    fn drain(cache: &mut Cache) -> BTreeMap<Region, Ready> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let expected = cache.pending();
        let mut received = BTreeMap::new();
        while cache.pending() > 0 {
            if let Some(result) = cache.try_recv() {
                assert!(received.insert(result.region, result).is_none());
            } else {
                assert!(Instant::now() < deadline, "pending {}", cache.pending());
                thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(received.len(), expected);
        assert!(cache.try_recv().is_none());
        received
    }

    #[test]
    fn blended_interfaces_follow_neighbor_identity_across_all_seams() {
        for side in 0..6 {
            let mut cache = Cache::new(2, PALETTE);
            let other = adjacent(CENTER, side).unwrap();
            cache.set_coverage(Coverage::from_lists(&[], &[1, 2]).unwrap());
            cache.insert(CENTER, filled(1)).unwrap();
            cache.insert(other, filled(1)).unwrap();
            let merged = drain(&mut cache);
            for ready in merged.values() {
                assert_eq!(ready.mesh.blended.len(), 5 * EDGE * EDGE);
                assert_eq!(ready.mesh.upload_bytes(), 12 + 5 * 256 * 8);
                assert!(ready.mesh.indices.is_empty());
            }
            cache.insert(other, filled(2)).unwrap();
            assert_eq!(
                drain(&mut cache)[&CENTER].mesh.blended.len(),
                6 * EDGE * EDGE
            );
            cache.insert(other, filled(3)).unwrap();
            assert_eq!(
                drain(&mut cache)[&CENTER].mesh.blended.len(),
                5 * EDGE * EDGE
            );
            cache.set_coverage(Coverage::from_lists(&[1], &[2]).unwrap());
            let rebuilt = drain(&mut cache);
            assert!(rebuilt[&CENTER].mesh.blended.is_empty());
            // Cutouts reveal the internal planes in both directions.
            // One outside face still touches an opaque neighbor.
            assert_eq!(rebuilt[&CENTER].mesh.indices.len(), (6 * EDGE - 1) * 6);
        }
    }

    #[test]
    fn cutouts_invalidate_occlusion_including_in_flight_seams() {
        let mut cache = Cache::new(2, PALETTE);
        let neighbor = adjacent(CENTER, 0).unwrap();
        cache.insert(CENTER, filled(1)).unwrap();
        cache.insert(neighbor, filled(2)).unwrap();
        let mask = Coverage::new(&[2, 3]).unwrap();
        assert!(cache.set_coverage(mask));
        let visible = drain(&mut cache);
        assert_eq!(visible[&CENTER].mesh.indices.len(), 36);
        assert!(!cache.set_coverage(mask));
        cache.insert(neighbor, filled(3)).unwrap();
        assert_eq!(cache.pending(), 1);
        cache.insert(neighbor, filled(1)).unwrap();
        assert_eq!(drain(&mut cache)[&CENTER].mesh.indices.len(), 30);
        cache.insert(neighbor, filled(2)).unwrap();
        assert_eq!(drain(&mut cache)[&CENTER].mesh.indices.len(), 36);
        cache.reset();
        cache.insert(CENTER, filled(1)).unwrap();
        cache.insert(neighbor, filled(2)).unwrap();
        assert_eq!(drain(&mut cache)[&CENTER].mesh.indices.len(), 30);
    }

    #[test]
    fn insertion_and_removal_rebuild_all_six_shared_faces() {
        let mut cache = Cache::new(7, PALETTE);
        for side in 0..6 {
            cache
                .insert(adjacent(CENTER, side).unwrap(), filled(1))
                .unwrap();
        }
        let outer = drain(&mut cache);
        assert!(outer.values().all(|r| r.mesh.indices.len() == 36));
        cache.insert(CENTER, filled(1)).unwrap();
        let joined = drain(&mut cache);
        assert_eq!(joined.len(), 7);
        assert!(joined[&CENTER].mesh.indices.is_empty());
        for (region, original) in outer {
            assert_eq!(joined[&region].mesh.indices.len(), 30);
            assert!(joined[&region].revision > original.revision);
        }

        assert!(cache.remove(CENTER));
        assert!(!cache.remove(CENTER));
        let exposed = drain(&mut cache);
        assert_eq!(exposed.len(), 6);
        assert!(exposed.values().all(|r| r.mesh.indices.len() == 36));
    }

    #[test]
    fn an_edit_invalidates_only_changed_seams() {
        let mut cache = Cache::new(7, PALETTE);
        let mut data = filled(1);
        cache.insert(CENTER, data.clone()).unwrap();
        for side in 0..6 {
            cache
                .insert(adjacent(CENTER, side).unwrap(), filled(1))
                .unwrap();
        }
        drain(&mut cache);
        cache.insert(CENTER, filled(1)).unwrap();
        assert_eq!(cache.pending(), 0);
        Arc::make_mut(&mut data)[1 + EDGE + EDGE * EDGE] = 0;
        Arc::make_mut(&mut data)[0] = 2; // Different material, unchanged occupancy.
        cache.insert(CENTER, data.clone()).unwrap();
        assert_eq!(drain(&mut cache).len(), 1);

        for side in 0..6 {
            let mut point = [3, 5, 2];
            point[side / 2] = (side & 1) * (EDGE - 1);
            let [x, y, z] = point;
            Arc::make_mut(&mut data)[x + EDGE * (y + EDGE * z)] = 0;
            cache.insert(CENTER, data.clone()).unwrap();
            let changes = drain(&mut cache);
            assert_eq!(changes.len(), 2);
            let other = adjacent(CENTER, side).unwrap();
            assert_eq!(changes[&other].mesh.indices.len(), 36);
            assert!(changes.contains_key(&CENTER));
        }
    }

    #[test]
    fn backpressure_coalesces_deferred_and_submitted_changes() {
        let count = 3 * WINDOW;
        let mut cache = Cache::new(count, PALETTE);
        let region = |i: usize| [i as i32 * 3, 0, 0];
        for i in 0..count {
            cache.insert(region(i), filled(1)).unwrap();
        }
        assert_eq!(cache.submitted, WINDOW);
        assert_eq!(cache.dirty.len(), count - WINDOW);
        assert_eq!(cache.insert(CENTER, filled(1)), Err(SubmitError::Full));
        for i in 0..32 {
            cache.insert(region(0), filled(i % 2)).unwrap();
            cache.insert(region(count - 1), filled(i % 2)).unwrap();
            assert_eq!(cache.pending(), count);
            assert_eq!(cache.submitted, WINDOW);
        }
        cache.insert(region(0), filled(0)).unwrap();
        cache.insert(region(count - 1), filled(0)).unwrap();
        assert!(cache.remove(region(1)));
        assert!(cache.remove(region(count - 2)));
        let results = drain(&mut cache);
        assert_eq!(results.len(), count - 2);
        assert!(!results.contains_key(&region(1)));
        assert!(!results.contains_key(&region(count - 2)));
        for i in [0, count - 1] {
            assert!(results[&region(i)].mesh.indices.is_empty());
        }
        cache.insert(CENTER, filled(0)).unwrap();
        assert!(drain(&mut cache)[&CENTER].mesh.vertices.is_empty());
    }

    #[test]
    fn deferred_tickets_survive_multiple_windows_of_cancellations() {
        let count = 6 * WINDOW;
        let mut cache = Cache::new(count, PALETTE);
        let region = |i: usize| [0, 0, i as i32 * 2];
        for i in 0..count {
            cache.insert(region(i), filled(1)).unwrap();
        }
        // Keep ticket 1 outstanding while cancellations evict several windows
        // of recorded revisions. Each replacement joins the back of the queue.
        for i in 1..4 * WINDOW {
            assert!(matches!(cache.regions[&region(i)].work, Work::Submitted(_)));
            cache.insert(region(i), filled(0)).unwrap();
            assert_eq!(cache.pending(), count);
        }
        assert!(cache.remove(region(0)));
        cache.insert(region(0), filled(0)).unwrap();
        let received = drain(&mut cache);
        for i in 0..count {
            let result = &received[&region(i)];
            assert_eq!(result.mesh.indices.is_empty(), i < 4 * WINDOW);
        }
    }
    #[test]
    fn reset_forgets_queued_outputs_and_extreme_coordinates_never_wrap() {
        let mut disabled = Cache::new(0, PALETTE);
        assert_eq!(disabled.insert(CENTER, filled(0)), Err(SubmitError::Full));
        let mut cache = Cache::new(usize::MAX, PALETTE);
        assert_eq!(cache.capacity, MAX_REGIONS);
        for axis in 0..3 {
            for bound in [i32::MIN, i32::MAX] {
                let mut region = [0; 3];
                region[axis] = bound;
                cache.insert(region, filled(1)).unwrap();
            }
        }
        let meshes = drain(&mut cache);
        assert_eq!(meshes.len(), 6);
        assert!(meshes.values().all(|r| r.mesh.indices.len() == 36));
        for i in 0..2 * WINDOW {
            cache.insert([i as i32, 0, 0], filled(1)).unwrap();
        }
        cache.reset();
        assert_eq!(cache.pending(), 0);
        assert!(!cache.remove([0; 3]));
        cache.insert([0; 3], filled(0)).unwrap();
        assert!(drain(&mut cache)[&[0; 3]].mesh.indices.is_empty());
    }
}
