//! Lightning: where a bolt runs, and how bright it is from one moment to the next.
use crate::draw::Bolt;

/// One piece of a bolt, as a mesh corner: an end, which side and which end,
/// nothing, the other end, and its width in blocks. Its brightness is the tile.
pub type Corner = [f32; 10];

/// Bolts start inside the clouds.
const CLOUDS: f32 = 205.;
/// How long a bolt can be seen.
pub const LASTS: f32 = 1.2;
/// The first, faint channel takes this long to feel its way to the ground.
const LEADER: f32 = 0.04;

pub(crate) struct Dice(pub u32);
impl Dice {
    /// From 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mixed = (self.0 ^ self.0 >> 15).wrapping_mul(0x2c1b_3c6d);
        (mixed ^ mixed >> 13) as f32 / u32::MAX as f32
    }
    /// From -1 to 1.
    pub fn both(&mut self) -> f32 {
        self.roll() * 2. - 1.
    }
}

/// How bright a bolt is, and its branches. The same channel lights up several
/// times. Only the first time do the branches carry much of it.
pub fn brightness(bolt: &Bolt) -> [f32; 2] {
    let t = bolt.age - LEADER;
    if t < 0. || bolt.age > LASTS {
        return [0.; 2];
    }
    let mut dice = Dice(bolt.seed ^ 0x9e37_79b9);
    let count = 3 + (dice.roll() * 3.) as usize;
    let (mut at, mut main, mut side) = (0., 0., 0.);
    for i in 0..count {
        let power = if i == 0 { 1. } else { 0.35 + 0.6 * dice.roll() };
        if t >= at {
            // A sharp stroke, then current that keeps the channel hot.
            let light = power * ((at - t) / 0.032).exp() + power * 0.14 * ((at - t) / 0.13).exp();
            main += light;
            side += light * if i == 0 { 1. } else { 0.12 };
        }
        at += 0.045 + 0.11 * dice.roll();
    }
    [main, side]
}

fn add(a: [f32; 3], b: [f32; 3], by: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + b[i] * by)
}
fn way(a: [f32; 3], b: [f32; 3]) -> ([f32; 3], f32) {
    let d = [0, 1, 2].map(|i| b[i] - a[i]);
    let long = d.iter().map(|n| n * n).sum::<f32>().sqrt().max(1e-3);
    (d.map(|n| n / long), long)
}
/// A jagged line: every half gets its own bend, down to the smallest.
fn jagged(dice: &mut Dice, a: [f32; 3], b: [f32; 3], halvings: u32, wild: f32) -> Vec<[f32; 3]> {
    let mut line = vec![a, b];
    for _ in 0..halvings {
        let mut next = Vec::with_capacity(line.len() * 2);
        for pair in line.windows(2) {
            let (_, long) = way(pair[0], pair[1]);
            let mid = [0, 1, 2].map(|i| (pair[0][i] + pair[1][i]) / 2.);
            let off = [dice.both(), dice.both() * 0.35, dice.both()];
            next.extend([pair[0], add(mid, off, long * wild)]);
        }
        next.push(b);
        line = next;
    }
    line
}

struct Branch {
    line: Vec<[f32; 3]>,
    width: f32,
    /// 0 for the main channel, then one more for each fork.
    depth: usize,
    /// How far down the bolt it starts, from 0 to 1.
    from: f32,
}
fn branches(bolt: &Bolt, floor: f32) -> Vec<Branch> {
    let mut dice = Dice(bolt.seed);
    let high = (CLOUDS - floor).max(bolt.at[1] + 60.);
    let lean = (high - bolt.at[1]) * 0.22;
    let top = [
        bolt.at[0] + dice.both() * lean,
        high,
        bolt.at[2] + dice.both() * lean,
    ];
    let mut all = vec![Branch {
        line: jagged(&mut dice, top, bolt.at, 8, 0.17),
        width: 0.11,
        depth: 0,
        from: 0.,
    }];
    let mut next = 0;
    while next < all.len() && all.len() < 26 {
        let (line, depth, width) = (all[next].line.clone(), all[next].depth, all[next].width);
        let start = all[next].from;
        next += 1;
        if depth == 2 {
            continue;
        }
        let forks = [9, 2][depth];
        for _ in 0..forks {
            let share = 0.08 + 0.75 * dice.roll();
            let i = (share * (line.len() - 2) as f32) as usize;
            let (along, _) = way(line[i], line[(i + 6).min(line.len() - 1)]);
            // Outward and down, never back up.
            let turn = dice.roll() * std::f32::consts::TAU;
            let out = 0.55 + 0.5 * dice.roll();
            let aim = [
                along[0] + turn.cos() * out,
                along[1].min(-0.25),
                along[2] + turn.sin() * out,
            ];
            let left = (line[i][1] - bolt.at[1]).max(6.);
            let long = left * (0.16 + 0.40 * dice.roll()) * if depth == 0 { 1. } else { 0.5 };
            let mut end = add(line[i], aim, long);
            end[1] = end[1].max(bolt.at[1] + 2.);
            all.push(Branch {
                line: jagged(&mut dice, line[i], end, 6 - depth as u32, 0.19),
                width: width * 0.45,
                depth: depth + 1,
                from: start + (1. - start) * share,
            });
        }
    }
    all
}

/// Both triangles of every piece of all bolts.
pub fn shapes(bolts: &[Bolt], floor: f32) -> Vec<Corner> {
    let mut out = Vec::new();
    for bolt in bolts.iter().filter(|b| b.age < LASTS) {
        let [main, side] = brightness(bolt);
        let reached = (bolt.age / LEADER).min(1.);
        for b in branches(bolt, floor) {
            let count = (b.line.len() - 1) as f32;
            for (i, pair) in b.line.windows(2).enumerate() {
                let along = i as f32 / count;
                let down = b.from + (1. - b.from) * along;
                if down > reached {
                    break;
                }
                // Branches run out toward their ends.
                let thin = if b.depth == 0 { 1. } else { 1. - along * 0.85 };
                let power = if main <= 0. {
                    0.012 + 0.10 * (1. - (reached - down) * 6.).max(0.)
                } else if b.depth == 0 {
                    main
                } else {
                    side * [1., 0.42, 0.22][b.depth] * thin
                };
                if power < 0.002 {
                    continue;
                }
                let ([x, y, z], [i, j, k]) = (pair[0], pair[1]);
                let power = f32::from_bits((power * 4096.) as u32);
                let wide = b.width * thin;
                for (side, end) in [
                    (-1., 0.),
                    (1., 0.),
                    (1., 1.),
                    (-1., 0.),
                    (1., 1.),
                    (-1., 1.),
                ] {
                    out.push([x, y, z, side, end, power, i, j, k, wide]);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bolts_flash_again_and_go_out() {
        for seed in 1..40 {
            let at = |age| Bolt {
                at: [8., 64., 8.],
                age,
                seed,
            };
            let light: Vec<f32> = (0..120)
                .map(|i| brightness(&at(i as f32 / 100.))[0])
                .collect();
            assert_eq!(light[2], 0., "the leader is no flash");
            assert!(light[4] > 1., "{seed}: {}", light[4]);
            let rises = light.windows(2).filter(|w| w[1] > w[0] + 0.1).count();
            assert!(rises >= 2, "{seed}: {rises}");
            assert!(light[119] < 0.01, "{seed}: {}", light[119]);
            let shape = shapes(&[at(0.05)], 0.);
            assert!(
                (600 * 3..6000 * 3).contains(&shape.len()),
                "{}",
                shape.len()
            );
            assert!(shape.iter().flatten().take(5).all(|n| n.is_finite()));
            // It hits what it is meant to hit.
            let near = |c: &Corner| {
                c[6..9]
                    .iter()
                    .zip([8., 64., 8.])
                    .all(|(a, b)| (a - b).abs() < 1e-3)
            };
            assert!(shape.iter().any(near));
            assert!(shapes(&[at(LASTS + 0.1)], 0.).is_empty());
        }
    }
}
