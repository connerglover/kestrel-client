//! Conservative clearance for walking and manual clicks. The server
//! remains authoritative. This check never adjusts or generates a step.

use crate::{Data, Region, View, index, play::Readiness};
use std::collections::BTreeMap;

const HALF_WIDTH: f64 = 0.30;
const LIMIT: f64 = 30_000_000.0;

impl View {
    pub(crate) fn known_state(&self, position: [i32; 3]) -> Option<u16> {
        ray_state(
            &self.data,
            |column| self.biomes.contains_key(&column),
            position,
        )
    }
}

fn ray_state(
    sections: &BTreeMap<Region, Data>,
    full_column: impl Fn([i32; 2]) -> bool,
    position @ [x, y, z]: [i32; 3],
) -> Option<u16> {
    let inside = |v| (-LIMIT..LIMIT).contains(&f64::from(v));
    let region = position.map(|v| v.div_euclid(16));
    if !(0..256).contains(&y) || !inside(x) || !inside(z) || !full_column([region[0], region[2]]) {
        return None;
    }
    // A full column establishes omitted sections as air. If an edit has
    // allocated a section, require its snapshot before trusting a clear ray.
    match sections.get(&region) {
        None => Some(0),
        Some(data) if data.received => {
            Some(data.states[index(position.map(|v| v.rem_euclid(16) as usize))])
        }
        Some(_) => None,
    }
}

// ID and metadata reference: https://www.digminecraft.com/lists/item_name_list_pc_1_8.php
// Provisional ordinary full cubes only. A renderer mapping never grants
// footing. In particular, ice, packed ice, slime and soul sand stay out.
// Sand and gravel count only while present in the server's column.
fn supports(word: u16) -> bool {
    matches!(
        (word >> 4, word & 0xf),
        (1, 0..=6)              // stone, granite, diorite and andesite
        | (2 | 4 | 7 | 13, 0)   // grass, cobblestone, bedrock and gravel
        | (3, 0..=2)            // dirt, coarse dirt and podzol
        | (5, 0..=5)            // planks
        | (12, 0..=1)           // sand and red sand
        | (17, 0..=3) | (162, 0..=1) // vertical logs
        | (14..=16 | 21 | 56 | 73 | 74 | 129 | 153, 0) // ores
        | (22 | 41 | 42 | 57 | 133 | 152 | 173, 0) // mineral blocks
        | (24 | 179, 0..=2)     // sandstone and red sandstone
        | (35, 0..=15)          // wool
        | (45 | 47..=49, 0)     // bricks, bookshelf, mossy cobblestone, obsidian
        | (80 | 82 | 172, 0)    // snow block, clay and hardened clay
        | (87 | 89 | 112 | 121, 0) // netherrack, glowstone, nether brick, end stone
        | (98, 0..=3)           // stone bricks
        | (103 | 110 | 169, 0)  // melon, mycelium and sea lantern
        | (155 | 168, 0..=2) // quartz (upright pillar only) and prismarine
    )
}

pub(crate) fn allows(view: &View, from: [f64; 3], to: [f64; 3]) -> bool {
    classify(view, from, to) == Readiness::Ready
}

pub(crate) fn readiness(view: &View, feet: [f64; 3]) -> Readiness {
    classify(view, feet, feet)
}

fn classify(view: &View, from: [f64; 3], to: [f64; 3]) -> Readiness {
    swept_clearance(
        &view.data,
        |column| view.biomes.contains_key(&column),
        from,
        to,
    )
}

fn swept_clearance(
    sections: &BTreeMap<Region, Data>,
    full_column: impl Fn([i32; 2]) -> bool,
    [x, y, z]: [f64; 3],
    [tx, ty, tz]: [f64; 3],
) -> Readiness {
    if y != ty
        || !(1.0..=254.0).contains(&y)
        || y.fract() != 0.0
        || [x, z, tx, tz]
            .iter()
            .any(|v| !v.is_finite() || v.abs() >= LIMIT - HALF_WIDTH)
        || (tx - x).hypot(tz - z) > 0.25
    {
        return Readiness::Unsupported;
    }

    // Include touches at either edge and the entire swept rectangle, even
    // diagonal corners. At most two columns per axis for a quarter-block step.
    let span = |a: f64, b: f64| {
        (a.min(b) - HALF_WIDTH).ceil() as i32 - 1..=(a.max(b) + HALF_WIDTH).floor() as i32
    };
    let state = |position: [i32; 3]| {
        let region = position.map(|v| v.div_euclid(16));
        sections.get(&region).map_or(0, |data| {
            data.states[index(position.map(|v| v.rem_euclid(16) as usize))]
        })
    };
    let feet = y as i32;
    let mut result = Readiness::Ready;
    for i in span(x, tx) {
        for k in span(z, tz) {
            // Column membership authorizes all three reads together. A full
            // column establishes air in omitted sections until edited or
            // unloaded. A section snapshot alone cannot establish membership.
            if !full_column([i.div_euclid(16), k.div_euclid(16)]) {
                return Readiness::WaitingTerrain;
            }
            // Wait for the entire footprint before classifying a seam as
            // unsupported, independent of the arrival order of its columns.
            if !supports(state([i, feet - 1, k]))
                || state([i, feet, k]) != 0
                || state([i, feet + 1, k]) != 0
            {
                result = Readiness::Unsupported;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use Readiness::{Ready, Unsupported, WaitingTerrain};

    fn clear(sections: &BTreeMap<Region, Data>, from: [f64; 3], to: [f64; 3]) -> bool {
        swept_clearance(sections, |_| true, from, to) == Ready
    }

    fn floor(word: u16) -> Data {
        let mut data = Data::empty();
        data.received = true;
        for x in 0..16 {
            for z in 0..16 {
                data.states[index([x, 3, z])] = word;
            }
        }
        data
    }

    #[test]
    fn ray_needs_the_right_column_and_a_snapshot_for_allocated_sections() {
        let mut sections = BTreeMap::new();
        let loaded = |column| column == [-2, 0];
        let pos = [-17, 32, 7];
        assert_eq!(ray_state(&sections, loaded, pos), Some(0));
        assert_eq!(ray_state(&sections, loaded, [-16, 32, 7]), None);
        let mut edited = Data::empty();
        edited.states[index([15, 0, 7])] = 0x1234;
        let key = [-2, 2, 0];
        sections.insert(key, edited);
        assert_eq!(ray_state(&sections, loaded, [-18, 32, 7]), None);
        sections.get_mut(&key).unwrap().received = true;
        assert_eq!(ray_state(&sections, loaded, pos), Some(0x1234));
        assert_eq!(ray_state(&sections, loaded, [-18, 32, 7]), Some(0));
        assert_eq!(ray_state(&sections, |_| false, pos), None);
    }

    #[test]
    fn omitted_air_stops_at_the_world_edges() {
        let sections = BTreeMap::new();
        let state = |p| ray_state(&sections, |_| true, p);
        assert_eq!(state([-30_000_000, 255, 29_999_999]), Some(0));
        for pos in [
            [-30_000_001, 0, 0],
            [0, 0, 30_000_000],
            [0, -1, 0],
            [0, 256, 0],
        ] {
            assert_eq!(state(pos), None);
        }
    }

    #[test]
    fn stationary_negative_corner_waits_for_every_column_and_rechecks_unload() {
        let feet = [-16., 4., 0.];
        let columns = [[-2, -1], [-2, 0], [-1, -1], [-1, 0]];
        let sections = BTreeMap::from(columns.map(|[x, z]| ([x, 0, z], floor(16))));
        let mut loaded = std::collections::BTreeSet::new();
        let status = |loaded: &std::collections::BTreeSet<_>| {
            swept_clearance(&sections, |c| loaded.contains(&c), feet, feet)
        };
        for column in columns {
            assert_eq!(status(&loaded), WaitingTerrain);
            loaded.insert(column);
        }
        assert_eq!(status(&loaded), Ready);
        loaded.remove(&[-2, 0]);
        assert_eq!(status(&loaded), WaitingTerrain);
    }

    #[test]
    fn mixed_unsupported_and_missing_columns_wait_in_either_arrival_order() {
        let feet = [0., 4., -0.5];
        let sections = BTreeMap::from([([-1, 0, -1], floor(23)), ([0, 0, -1], floor(23))]);
        for first in [[-1, -1], [0, -1]] {
            assert_eq!(
                swept_clearance(&sections, |column| column == first, feet, feet),
                WaitingTerrain
            );
        }
        assert_eq!(
            swept_clearance(&sections, |_| true, feet, feet),
            Unsupported
        );
    }

    #[test]
    fn stationary_omitted_air_is_clear_but_omitted_floor_is_unsupported() {
        let feet = [-0.5, 16., 3.5];
        let status = |sections: &BTreeMap<Region, Data>| {
            swept_clearance(sections, |column| column == [-1, 0], feet, feet)
        };
        let mut sections = BTreeMap::new();
        assert_eq!(status(&sections), Unsupported);
        let mut ground = Data::empty();
        ground.states[index([15, 15, 3])] = 16;
        sections.insert([-1, 0, 0], ground);
        assert_eq!(status(&sections), Ready);
        for height in [0, 1] {
            let mut obstruction = Data::empty();
            obstruction.states[index([15, height, 3])] = 16;
            sections.insert([-1, 1, 0], obstruction);
            assert_eq!(status(&sections), Unsupported);
        }
    }

    #[test]
    fn invalid_stationary_geometry_never_waits_for_a_column() {
        for feet in [
            [0.5, 4.5, 0.5],
            [0.5, 0., 0.5],
            [0.5, 255., 0.5],
            [f64::NAN, 4., 0.5],
            [0.5, 4., LIMIT - HALF_WIDTH],
        ] {
            assert_eq!(
                swept_clearance(&BTreeMap::new(), |_| false, feet, feet),
                Unsupported
            );
        }
    }

    #[test]
    fn only_exact_trial_states_support_a_step() {
        for (word, allowed) in [
            (16, true),
            (32, true),
            (48, true),
            (112, true),
            (0, false),
            (17, true),
            (23, false),
            (44 << 4, false),
            (u16::MAX, false),
        ] {
            let sections = BTreeMap::from([([0; 3], floor(word))]);
            assert_eq!(clear(&sections, [0.5, 4., 0.5], [0.75, 4., 0.5]), allowed);
        }
    }

    #[test]
    fn support_is_limited_to_the_reviewed_ninety_words() {
        let mut accepted: Vec<u16> = [
            2, 4, 7, 13, 14, 15, 16, 21, 22, 41, 42, 45, 47, 48, 49, 56, 57, 73, 74, 80, 82, 87,
            89, 103, 110, 112, 121, 129, 133, 152, 153, 169, 172, 173,
        ]
        .map(|id: u16| id << 4)
        .to_vec();
        for (id, variants) in [
            (1, 7),
            (3, 3),
            (5, 6),
            (12, 2),
            (17, 4),
            (24, 3),
            (35, 16),
            (98, 4),
            (155, 3),
            (162, 2),
            (168, 3),
            (179, 3),
        ] {
            accepted.extend((0..variants).map(|meta| (id << 4) | meta));
        }
        accepted.sort_unstable();
        assert_eq!(accepted.len(), 90);
        let actual: Vec<_> = (0..=u16::MAX).filter(|&word| supports(word)).collect();
        assert_eq!(actual, accepted);
    }

    #[test]
    fn mapped_leaves_glass_and_ice_neither_support_nor_clear_a_step() {
        let terrain = crate::terrain::Terrain::load(None, &[]).unwrap();
        // Only the leading edge enters the adjacent column during this step.
        let from = [-0.35, 4., 2.5];
        let to = [-0.25, 4., 2.5];
        let mut sections = BTreeMap::from([([-1, 0, 0], floor(16)), ([0; 3], floor(16))]);
        assert!(clear(&sections, from, to));

        for id in [18, 161, 20, 95, 79] {
            for meta in 0..16 {
                let word = (id << 4) | meta;
                // Leaf decay flags preserve species. The second leaf family
                // only defines two species. Plain glass and ice use metadata 0.
                let mapped = match id {
                    18 | 95 => true,
                    161 => meta & 3 < 2,
                    _ => meta == 0,
                };
                assert_eq!(terrain.slot(word).is_some(), mapped, "{id}:{meta}");
                for (height, original) in [(3, 16), (4, 0), (5, 0)] {
                    let cell = index([0, height, 2]);
                    sections.get_mut(&[0; 3]).unwrap().states[cell] = word;
                    assert!(clear(&sections, from, from));
                    for start in [from, to] {
                        assert_eq!(
                            swept_clearance(&sections, |_| true, start, to),
                            Unsupported,
                            "{id}:{meta} at y={height}, start={start:?}"
                        );
                    }
                    sections.get_mut(&[0; 3]).unwrap().states[cell] = original;
                }
            }
        }
        assert!(clear(&sections, from, to));
    }

    #[test]
    fn mixed_floor_stops_at_partial_slippery_or_unrecognized_neighbors() {
        let from = [-0.4, 4., 2.5];
        let to = [-0.2, 4., 2.5];
        let mut sections = BTreeMap::from([([-1, 0, 0], floor((12 << 4) | 1))]);
        // The player remains above red sand until the leading edge crosses
        // into the second column. Every touched floor cell must be eligible.
        for id in [8, 44, 53, 60, 78, 79, 88, 165, 174, 4095] {
            sections.insert([0, 0, 0], floor(id << 4));
            assert!(clear(&sections, from, from));
            assert!(!clear(&sections, from, to), "block {id}");
        }
        sections.insert([0, 0, 0], floor((35 << 4) | 15));
        assert!(clear(&sections, from, to));
        let next = sections.get_mut(&[0, 0, 0]).unwrap();
        next.states[index([0, 4, 2])] = 13 << 4;
        assert!(!clear(&sections, from, to));
    }

    #[test]
    fn negative_seam_requires_all_four_corners_and_received_air() {
        let from = [-16.4, 4., -0.25];
        let to = [-16.25, 4., -0.4];
        let mut sections = BTreeMap::from([
            ([-2, 0, -1], floor(16)),
            ([-2, 0, 0], floor(16)),
            ([-1, 0, -1], floor(16)),
        ]);
        // The fourth corner enters the footprint only midway through the step.
        assert!(!clear(&sections, from, to));
        let corner = [-1, 0, 0];
        let mut data = floor(16);
        data.received = false;
        sections.insert(corner, data);
        assert_eq!(
            swept_clearance(&sections, |c| c != [-1, 0], from, to),
            WaitingTerrain
        );
        sections.insert(corner, floor(16));
        assert!(clear(&sections, from, to));
        for (height, word) in [(3, 0), (4, 1), (5, 16)] {
            let mut data = floor(16);
            data.states[index([0, height, 0])] = word;
            sections.insert(corner, data);
            assert!(!clear(&sections, to, from));
        }
    }

    #[test]
    fn head_must_be_known_across_section_boundary() {
        let mut data = floor(16);
        data.states[index([2, 14, 3])] = 16;
        let mut sections = BTreeMap::from([([0; 3], data)]);
        let from = [2.5, 15., 3.5];
        let to = [2.6, 15., 3.5];
        assert_eq!(
            swept_clearance(&sections, |_| false, from, to),
            WaitingTerrain
        );
        assert!(clear(&sections, from, to));
        let mut head = Data::empty();
        head.states[index([2, 0, 3])] = 16;
        sections.insert([0, 1, 0], head);
        assert!(!clear(&sections, from, to));
        sections.insert([0, 1, 0], floor(16));
        assert!(clear(&sections, from, to));
    }

    #[test]
    fn omitted_air_requires_the_correct_column_on_each_side_of_a_seam() {
        let mut floor = Data::empty();
        floor.received = true;
        floor.states[index([15, 15, 3])] = 16;
        floor.states[index([0, 15, 3])] = 16;
        let mut sections = BTreeMap::from([([-1, 0, 0], floor)]);
        let from = [-0.35, 16., 3.5];
        let to = [-0.25, 16., 3.5];
        let left = |column| column == [-1, 0];
        assert_eq!(swept_clearance(&sections, left, from, from), Ready);
        assert_eq!(swept_clearance(&sections, left, from, to), WaitingTerrain);
        let mut right = Data::empty();
        right.received = true;
        right.states[index([0, 15, 3])] = 16;
        sections.insert([0, 0, 0], right);
        assert_eq!(swept_clearance(&sections, left, from, to), WaitingTerrain);
        assert_eq!(swept_clearance(&sections, |_| true, from, to), Ready);
    }

    #[test]
    fn section_snapshots_alone_cannot_restore_clearance_after_unload() {
        let sections = BTreeMap::from([([-1, 0, 0], floor(16)), ([0, 0, 0], floor(16))]);
        let from = [-0.35, 4., 3.5];
        let to = [-0.25, 4., 3.5];
        let mut loaded = std::collections::BTreeSet::from([[-1, 0], [0, 0]]);
        let check = |loaded: &std::collections::BTreeSet<_>, destination| {
            swept_clearance(&sections, |c| loaded.contains(&c), from, destination)
        };
        assert_eq!(check(&loaded, to), Ready);
        // Even a complete section may not authorize stepping into a column
        // that has lost its baseline. The current footprint remains valid.
        loaded.remove(&[0, 0]);
        assert_eq!(check(&loaded, from), Ready);
        assert_eq!(check(&loaded, to), WaitingTerrain);
        loaded.clear();
        assert_eq!(check(&loaded, from), WaitingTerrain);
        loaded.extend([[-1, 0], [0, 0]]);
        assert_eq!(check(&loaded, to), Ready);
    }

    #[test]
    fn step_length_is_horizontal_distance_and_feet_must_stay_level() {
        let sections = BTreeMap::from([([0; 3], floor(16))]);
        let from = [0.5, 4., 0.5];
        for to in [
            [0.7, 4., 0.7],
            [0.751, 4., 0.5],
            [0.5, 4.1, 0.5],
            [f64::NAN, 4., 0.5],
            [0.5, 4., f64::INFINITY],
        ] {
            assert!(!clear(&sections, from, to));
            assert!(!clear(&sections, to, from));
        }
        assert!(!clear(&sections, [0.5, 4.1, 0.5], [0.6, 4.1, 0.5]));
    }
    #[test]
    fn reject_outer_edge_even_if_the_view_stores_both_columns() {
        let sections = BTreeMap::from([
            ([1_874_999, 0, 0], floor(16)),
            ([1_875_000, 0, 0], floor(16)),
        ]);
        let from = [LIMIT - 0.4, 4., 0.5];
        assert!(clear(&sections, from, [LIMIT - 0.5, 4., 0.5]));
        assert!(!clear(&sections, from, [LIMIT - 0.25, 4., 0.5]));
    }
}
