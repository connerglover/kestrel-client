//! Where a fossil can still lie in the excavator, and which place to dig next.
use std::collections::BTreeSet;

/// The name, the word on the fossil, its tiles, and how it can lie.
type Shape = (
    &'static str,
    &'static str,
    &'static [u8],
    &'static [(i32, bool)],
);
/// A place in the menu: its column and its row.
type Spot = (i32, i32);
/// How a shape can lie: turned to the right so many times, and whether it is upside down first.
const ALL: &[(i32, bool)] = &[
    (0, false),
    (1, false),
    (2, false),
    (3, false),
    (0, true),
    (1, true),
    (2, true),
    (3, true),
];
/// Each kind with the percentage that its first part gives, its shape as columns and rows, and how
/// it can lie.
const KINDS: &[Shape] = &[
    ("Tusk", "12.5%", b"0203041120313342", ALL),
    (
        "Webbed",
        "10%",
        b"02112030313233405162",
        &[(0, false), (0, true)],
    ),
    (
        "Club",
        "9.1%",
        b"0203121321304050606271",
        &[(0, false), (2, false), (0, true), (2, true)],
    ),
    (
        "Spine",
        "8.3%",
        b"021112202122303132414252",
        ALL.split_at(4).0,
    ),
    ("Claw", "7.7%", b"03121421233132344041424351", ALL),
    (
        "Footprint",
        "7.7%",
        b"02111213212223303234404244",
        ALL.split_at(4).0,
    ),
    ("Helix", "7.1%", b"0001020410121420243031323334", ALL),
    (
        "Ugly",
        "6.2%",
        b"01101112202122233031323340414251",
        ALL.split_at(4).0,
    ),
];
/// Where to begin, so that few digs are enough: with at least 18 chisels, and with fewer.
const FIRST: [[Spot; 8]; 2] = [
    [
        (4, 2),
        (5, 4),
        (3, 3),
        (5, 2),
        (3, 1),
        (7, 3),
        (1, 2),
        (3, 4),
    ],
    [
        (4, 2),
        (5, 3),
        (3, 2),
        (7, 2),
        (1, 3),
        (3, 4),
        (5, 1),
        (4, 3),
    ],
];

/// What is known: slots that still have dirt, slots that show a part of the fossil, the percentage
/// of the first part if one was found, and how many chisels there were at first.
pub struct Site<'a> {
    pub dirt: &'a BTreeSet<usize>,
    pub parts: &'a BTreeSet<usize>,
    pub first: Option<&'a str>,
    pub chisels: i32,
}
/// The slot to dig next, how likely a part is there, and which fossils it can be.
pub fn next(site: &Site) -> Option<(usize, f64, Vec<&'static str>)> {
    let slot = |(x, y): Spot| (y * 9 + x) as usize;
    let mut hits = [0u32; 54];
    let mut ways = 0;
    let mut names = Vec::new();
    for (name, first, shape, turns) in KINDS {
        if site.first.is_some_and(|f| f != *first) {
            continue;
        }
        let digit = |b: u8| i32::from(b - b'0');
        let shape: Vec<Spot> = shape
            .chunks(2)
            .map(|c| (digit(c[0]), digit(c[1])))
            .collect();
        let mut seen = BTreeSet::new();
        for (turns, over) in *turns {
            let mut one = shape.clone();
            if *over {
                one.iter_mut().for_each(|p| p.1 = -p.1);
            }
            for _ in 0..*turns {
                one.iter_mut().for_each(|p| *p = (-p.1, p.0));
            }
            let (x, y) = (
                one.iter().map(|p| p.0).min()?,
                one.iter().map(|p| p.1).min()?,
            );
            one.iter_mut().for_each(|p| *p = (p.0 - x, p.1 - y));
            one.sort_unstable();
            if seen.insert(one.clone()) {
                for at in 0..54 {
                    let (x, y) = (at % 9, at / 9);
                    let all: Vec<Spot> = one.iter().map(|p| (p.0 + x, p.1 + y)).collect();
                    let good = all.iter().all(|p| {
                        p.0 < 9 && p.1 < 6 && {
                            let s = slot(*p);
                            site.dirt.contains(&s) || site.parts.contains(&s)
                        }
                    }) && site
                        .parts
                        .iter()
                        .all(|s| all.iter().any(|p| slot(*p) == *s));
                    if good {
                        ways += 1;
                        all.iter().for_each(|p| hits[slot(*p)] += 1);
                        if names.last() != Some(name) {
                            names.push(*name);
                        }
                    }
                }
            }
        }
    }
    let part = |s: usize| f64::from(hits[s]) / f64::from(ways.max(1));
    let first = FIRST[usize::from(site.chisels < 18)].map(slot);
    let dug: Vec<usize> = (0..54).filter(|s| !site.dirt.contains(s)).collect();
    if site.parts.is_empty() && dug.iter().all(|s| first.contains(s)) {
        // Nothing was found yet, and only these places were tried.
        let at = first.into_iter().find(|s| site.dirt.contains(s))?;
        return Some((at, part(at), names));
    }
    // Of places that are as good, the one closest to the middle takes fewer digs.
    let middle = |s: usize| (s as i32 % 9 - 4).abs() + (s as i32 / 9 - 2).abs();
    let best = { site.dirt.iter() }.max_by_key(|s| (hits[**s], -middle(**s)))?;
    (hits[*best] > 0).then(|| (*best, part(*best), names))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dig for a fossil until all of it is found, and count the digs.
    fn dig(kind: usize, x: i32, y: i32, chisels: i32) -> usize {
        let (_, first, shape, _) = KINDS[kind];
        let whole: BTreeSet<usize> = { shape.chunks(2) }
            .map(|c| {
                usize::from(c[0] - b'0') + x as usize + 9 * (usize::from(c[1] - b'0') + y as usize)
            })
            .collect();
        let mut dirt: BTreeSet<usize> = (0..54).collect();
        let mut parts = BTreeSet::new();
        for n in 1..=54 {
            let site = Site {
                dirt: &dirt,
                parts: &parts,
                first: (!parts.is_empty()).then_some(first),
                chisels,
            };
            let (at, ..) = next(&site).expect("There is a way.");
            assert!(dirt.remove(&at), "It was dug already.");
            if whole.contains(&at) {
                parts.insert(at);
            }
            if parts == whole {
                return n;
            }
        }
        unreachable!()
    }
    #[test]
    fn every_fossil_is_found_with_eighteen_chisels() {
        for (kind, (name, _, shape, _)) in KINDS.iter().enumerate() {
            let wide = shape.iter().step_by(2).max().unwrap() - b'0';
            let high = shape.iter().skip(1).step_by(2).max().unwrap() - b'0';
            for x in 0..9 - i32::from(wide) {
                for y in 0..6 - i32::from(high) {
                    let n = dig(kind, x, y, 18);
                    assert!(n <= 18, "{name} at {x} {y} took {n}");
                }
            }
        }
    }
    #[test]
    fn there_are_404_ways() {
        let all: BTreeSet<usize> = (0..54).collect();
        let none = BTreeSet::new();
        let site = Site {
            dirt: &all,
            parts: &none,
            first: None,
            chisels: 18,
        };
        let (at, part, names) = next(&site).unwrap();
        assert_eq!((at, names.len()), (22, 8));
        // Other people counted 404 ways, 208 of them with a part in the middle.
        assert!((part - 0.515).abs() < 0.001, "{part}");
    }
}
