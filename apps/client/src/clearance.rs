//! Conservative clearance for the isolated flat-ground trial. The server
//! remains authoritative. This check never adjusts or generates a step.

use crate::{Data, Region, View, index};
use std::collections::BTreeMap;

// Trial assumptions, pending paired observations. Require exact legacy
// state words (stone, grass, dirt and bedrock, all with metadata zero).
const SUPPORT: [u16; 4] = [1 << 4, 2 << 4, 3 << 4, 7 << 4];
const HALF_WIDTH: f64 = 0.30;
const LIMIT: f64 = 30_000_000.0;

pub(crate) fn allows(view: &View, from: [f64; 3], to: [f64; 3]) -> bool {
    clear(&view.data, from, to)
}

fn clear(sections: &BTreeMap<Region, Data>, [x, y, z]: [f64; 3], [tx, ty, tz]: [f64; 3]) -> bool {
    if y != ty
        || !(1.0..=254.0).contains(&y)
        || y.fract() != 0.0
        || [x, z, tx, tz]
            .iter()
            .any(|v| !v.is_finite() || v.abs() >= LIMIT - HALF_WIDTH)
        || (tx - x).hypot(tz - z) > 0.25
    {
        return false;
    }

    // Include touches at either edge and the entire swept rectangle, even
    // diagonal corners. At most two columns per axis for a quarter-block step.
    let span = |a: f64, b: f64| {
        (a.min(b) - HALF_WIDTH).ceil() as i32 - 1..=(a.max(b) + HALF_WIDTH).floor() as i32
    };
    let state = |position: [i32; 3]| {
        let section = sections.get(&position.map(|v| v.div_euclid(16)))?;
        // A lone block change can allocate a zero-filled section. Those
        // placeholders do not establish that the body volume contains air.
        section
            .received
            .then(|| section.states[index(position.map(|v| v.rem_euclid(16) as usize))])
    };
    let feet = y as i32;
    span(x, tx).all(|i| {
        span(z, tz).all(|k| {
            state([i, feet - 1, k]).is_some_and(|word| SUPPORT.contains(&word))
                && state([i, feet, k]) == Some(0)
                && state([i, feet + 1, k]) == Some(0)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn only_exact_trial_states_support_a_step() {
        for (word, allowed) in [
            (16, true),
            (32, true),
            (48, true),
            (112, true),
            (0, false),
            (17, false),
            (44 << 4, false),
            (u16::MAX, false),
        ] {
            let sections = BTreeMap::from([([0; 3], floor(word))]);
            assert_eq!(clear(&sections, [0.5, 4., 0.5], [0.75, 4., 0.5]), allowed);
        }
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
        assert!(!clear(&sections, from, to));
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
        assert!(!clear(&sections, from, to));
        sections.insert([0, 1, 0], floor(16));
        assert!(clear(&sections, from, to));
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
