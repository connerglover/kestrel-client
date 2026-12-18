//! Schedule snapshots before assigning monotonic scene revisions. Mesh worker
//! tickets already issued to the scene must stay in submission order.
use kestrel_scene::Region;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Dirty {
    removals: BTreeSet<Region>,
    updates: BTreeMap<Region, Update>,
    by_age: BTreeSet<(u64, Region)>,
    by_distance: BTreeSet<(u64, Region)>,
    focus: Option<Region>,
    consecutive: u8,
}

struct Update {
    received: u64,
    // A neighbor relight alone does not invalidate the resident's block states.
    replaced: bool,
}

fn distance(focus: Option<Region>, region: Region) -> u64 {
    let Some(origin) = focus else { return 0 };
    // Protocol coordinates are bounded. Saturate for out-of-range test inputs.
    (0..3).fold(0u64, |sum, i| {
        sum.saturating_add(u64::from(origin[i].abs_diff(region[i])).pow(2))
    })
}

impl Dirty {
    pub fn len(&self) -> usize {
        self.updates.len() + self.removals.len()
    }

    pub fn removals(&self) -> usize {
        self.removals.len()
    }

    pub fn current(&self, region: Region) -> bool {
        !self.removals.contains(&region) && !self.updates.get(&region).is_some_and(|u| u.replaced)
    }

    pub fn pending_geometry(&self) -> impl Iterator<Item = Region> + '_ {
        self.updates
            .iter()
            .filter_map(|(&region, u)| u.replaced.then_some(region))
    }

    pub fn focus(&mut self, focus: Option<Region>) {
        if self.focus != focus {
            self.focus = focus;
            self.by_distance = self
                .updates
                .keys()
                .map(|&r| (distance(focus, r), r))
                .collect();
        }
    }

    pub fn update(&mut self, region: Region, received: u64, replaced: bool) {
        self.removals.remove(&region);
        if let Some(existing) = self.updates.get_mut(&region) {
            existing.replaced |= replaced;
            return;
        }
        self.updates.insert(region, Update { received, replaced });
        self.by_age.insert((received, region));
        self.by_distance
            .insert((distance(self.focus, region), region));
    }

    fn cancel(&mut self, region: Region) {
        if let Some(old) = self.updates.remove(&region) {
            self.by_age.remove(&(old.received, region));
            self.by_distance
                .remove(&(distance(self.focus, region), region));
            // Count deliveries only while a backlog survives. An unload can
            // clear the last waiter without publishing it to the scene.
            if self.updates.is_empty() {
                self.consecutive = 0;
            }
        }
    }

    pub fn unload(&mut self, region: Region, resident: bool) {
        self.cancel(region);
        if resident {
            self.removals.insert(region);
        }
    }

    // A continuously edited nearby section cannot monopolize even a budget
    // of one. Reserve every ninth successful update for the oldest ticket.
    pub fn next(&self) -> Option<Region> {
        if let Some(region) = self.removals.first() {
            return Some(*region);
        }
        let queue = if self.consecutive == 8 {
            &self.by_age
        } else {
            &self.by_distance
        };
        queue.first().map(|&(_, region)| region)
    }

    pub fn accepted(&mut self, region: Region) {
        if !self.removals.remove(&region) {
            self.consecutive = (self.consecutive + 1) % 9;
            self.cancel(region);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_moves_across_negative_sections_and_changes_first_delivery() {
        let mut dirty = Dirty::default();
        for x in -7..=5 {
            for z in -5..=7 {
                dirty.update([x, 0, z], 1, true);
            }
        }
        dirty.focus(Some([-1, 0, 1]));
        assert_eq!(dirty.next(), Some([-1, 0, 1]));
        dirty.accepted([-1, 0, 1]);
        dirty.focus(Some([5, 0, 7]));
        assert_eq!(dirty.next(), Some([5, 0, 7]));
        assert_eq!(dirty.len(), 168);
    }

    #[test]
    fn oldest_coalesced_edit_survives_constant_nearby_traffic() {
        let mut dirty = Dirty::default();
        dirty.focus(Some([0; 3]));
        dirty.update([7; 3], 0, false);
        assert!(dirty.current([7; 3]));
        for n in 1..=8 {
            dirty.update([0; 3], n, true);
            dirty.update([7; 3], n, true);
            assert_eq!(dirty.next(), Some([0; 3]));
            dirty.accepted([0; 3]);
        }
        dirty.update([0; 3], 9, true);
        assert!(!dirty.current([7; 3]));
        assert_eq!(dirty.next(), Some([7; 3]));
        dirty.accepted([7; 3]);
        assert!(dirty.current([7; 3]));
    }

    #[test]
    fn cancelling_the_last_waiter_restores_nearest_first_for_the_next_burst() {
        for resident in [false, true] {
            let mut dirty = Dirty::default();
            dirty.focus(Some([0; 3]));
            let waiting = [6, 0, 0];
            dirty.update(waiting, 1, true);
            for n in 2..=9 {
                dirty.update([0; 3], n, true);
                assert_eq!(dirty.next(), Some([0; 3]));
                dirty.accepted([0; 3]);
            }
            dirty.unload(waiting, resident);
            if resident {
                assert_eq!(dirty.next(), Some(waiting));
                dirty.accepted(waiting);
            }
            assert_eq!(dirty.next(), None);

            // The previous ninth (oldest) slot has no surviving waiter.
            dirty.focus(Some([-10, 0, 0]));
            dirty.update([-16, 0, 0], 10, true);
            dirty.update([-10, 0, 0], 11, true);
            assert_eq!(dirty.next(), Some([-10, 0, 0]));
        }
    }

    #[test]
    fn cancelled_replacements_leave_no_index_entries_or_lost_age_slots() {
        let mut dirty = Dirty::default();
        let waiting = [12, 0, 0];
        dirty.update(waiting, 1, true);
        for n in 2..=10 {
            let near = [n, 0, 0];
            dirty.focus(Some(near));
            dirty.update(near, n as u64, true);
            // Repeated arrivals and withdrawals before the next publication.
            for z in 1..=512 {
                let temporary = [n, 0, z];
                dirty.update(temporary, n as u64, true);
                dirty.update(temporary, n as u64, false);
                dirty.unload(temporary, false);
            }
            assert_eq!(dirty.len(), 2);
            assert_eq!(dirty.by_age.len(), 2);
            assert_eq!(dirty.by_distance.len(), 2);
            if n < 10 {
                assert_eq!(dirty.next(), Some(near));
                dirty.accepted(near);
            }
        }
        assert_eq!(dirty.next(), Some(waiting));
    }

    #[test]
    fn removals_precede_updates_and_same_key_reload_stays_hidden() {
        let mut dirty = Dirty::default();
        dirty.update([0; 3], 1, true);
        dirty.update([5; 3], 1, true);
        dirty.unload([5; 3], false);
        assert_eq!(dirty.len(), 1);
        dirty.unload([9; 3], true);
        assert_eq!(dirty.next(), Some([9; 3]));
        assert!(!dirty.current([9; 3]));
        dirty.update([9; 3], 2, true);
        dirty.update([9; 3], 3, false);
        assert_eq!(dirty.removals(), 0);
        assert_eq!(dirty.next(), Some([0; 3]));
        assert!(!dirty.current([9; 3]));
    }
}
