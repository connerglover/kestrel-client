//! What surfaces are made of. Every pixel of a block picture gets a direction,
//! a height, and how rough, shiny, soft and bright it is.
//!
//! Resource packs can bring these as two more pictures in the common LabPBR
//! layout. For all others they are worked out from the picture itself and the
//! shader pack's `materials.json`.
use serde::Deserialize;

/// Glow of a pixel at full strength, as `materials.json` counts it.
pub const BRIGHTEST: f32 = 16.;

/// Metals with a color of their own, by their number in LabPBR.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Metal {
    #[default]
    None,
    Iron,
    Gold,
    Aluminum,
    Chrome,
    Copper,
    Lead,
    Platinum,
    Silver,
    /// Reflects in the color of the picture.
    Colored,
}
impl Metal {
    fn code(self) -> Option<u8> {
        match self {
            Self::None => None,
            Self::Colored => Some(255),
            other => Some(229 + other as u8),
        }
    }
}

/// Which pixels a second material is for.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Pick {
    /// Colorful ones, such as the gems in an ore.
    Vivid,
    Bright,
    Dark,
    /// Red to yellow ones, such as flames in a furnace.
    Warm,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct Matter {
    pub rough: f32,
    /// How much smoother bright pixels are than dark ones.
    pub vary: f32,
    pub metal: Metal,
    /// How much a surface that isn't metal reflects when seen head-on.
    pub shine: f32,
    /// How bright it glows.
    pub glow: f32,
    /// How much light passes through, for leaves and the like.
    pub soft: f32,
    /// How much water it soaks up.
    pub porous: f32,
}
impl Default for Matter {
    fn default() -> Self {
        Self {
            rough: 0.85,
            vary: 0.2,
            metal: Metal::None,
            shine: 0.04,
            glow: 0.,
            soft: 0.,
            porous: 0.3,
        }
    }
}
/// The material of one picture, or of every picture with a matching name.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub rough: f32,
    pub vary: f32,
    pub metal: Metal,
    pub shine: f32,
    pub glow: f32,
    pub soft: f32,
    pub porous: f32,
    /// How far bright pixels stand out from dark ones. Less than zero turns
    /// that around.
    pub raise: f32,
    pub spots: Option<Spots>,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Spots {
    pub pick: Pick,
    /// From 0 to 1. More of it picks fewer pixels.
    pub over: f32,
    #[serde(flatten)]
    pub matter: Matter,
}
impl Default for Rule {
    fn default() -> Self {
        let m = Matter::default();
        Self {
            rough: m.rough,
            vary: m.vary,
            metal: m.metal,
            shine: m.shine,
            glow: m.glow,
            soft: m.soft,
            porous: m.porous,
            raise: 0.5,
            spots: None,
        }
    }
}
impl Rule {
    pub fn base(&self) -> Matter {
        Matter {
            rough: self.rough,
            vary: self.vary,
            metal: self.metal,
            shine: self.shine,
            glow: self.glow,
            soft: self.soft,
            porous: self.porous,
        }
    }
}

/// Rules by name. A `*` stands for any part of a name. The rule with the most
/// letters of its own wins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules(pub Vec<(String, Rule)>);
impl Rules {
    pub fn of(&self, name: &str) -> Rule {
        let fits = self.0.iter().filter(|(p, _)| fits(p, name));
        let best = fits.max_by_key(|(p, _)| (!p.contains('*'), p.len()));
        best.map(|r| r.1).unwrap_or_default()
    }
}
fn fits(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((start, rest)) => {
            let Some(name) = name.strip_prefix(start) else {
                return false;
            };
            rest.is_empty()
                || (0..=name.len())
                    .filter(|&i| name.is_char_boundary(i))
                    .any(|i| fits(rest, &name[i..]))
        }
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
fn vivid(c: [f32; 3]) -> f32 {
    let high = c[0].max(c[1]).max(c[2]);
    (high - c[0].min(c[1]).min(c[2])) / high.max(0.05)
}
/// How surely a pixel is one of the picked ones. `game.wgsl` does the same for
/// the held item.
fn picked(pick: Pick, over: f32, c: [f32; 3]) -> f32 {
    let v = match pick {
        Pick::Vivid => vivid(c),
        Pick::Bright => luma(c),
        Pick::Dark => 1. - luma(c),
        Pick::Warm => (c[0] - c[2]).max(0.) * f32::from(u8::from(c[0] >= c[1])),
    };
    ((v - over) / 0.04 + 0.5).clamp(0., 1.)
}
fn byte(v: f32) -> u8 {
    (v.clamp(0., 1.) * 255.).round() as u8
}
fn mean(a: u8, b: u8) -> u8 {
    a.midpoint(b)
}

/// Two pictures, four bytes for each pixel.
/// - `bumps`: direction across and down, open sky in corners, height
/// - `matter`: smoothness, reflection or metal, water or softness, glow
#[derive(Clone, Debug, PartialEq)]
pub struct Maps {
    pub bumps: Vec<u8>,
    pub matter: Vec<u8>,
}

fn matter(m: Matter, bright: f32) -> [u8; 4] {
    let rough = (m.rough + (0.5 - bright) * m.vary).clamp(0.02, 1.);
    [
        byte(1. - rough),
        m.metal.code().unwrap_or(byte(m.shine).min(229)),
        if m.soft > 0. {
            65 + (m.soft.min(1.) * 190.) as u8
        } else {
            (m.porous.clamp(0., 1.) * 64.) as u8
        },
        // Dark pixels of something bright are its frame, not its light.
        byte(m.glow / BRIGHTEST * ((bright - 0.3) / 0.4).clamp(0.05, 1.)),
    ]
}

/// Work out the maps of a square picture of red, green, blue and alpha.
pub fn made(rule: &Rule, edge: u32, pixels: &[u8]) -> Maps {
    let n = edge as usize;
    let color = |i: usize| [0, 1, 2].map(|c| f32::from(pixels[i * 4 + c]) / 255.);
    let full = |i: usize| pixels[i * 4 + 3] > 8;
    let bright: Vec<f32> = (0..n * n).map(|i| luma(color(i))).collect();
    let used = || (0..n * n).filter(|&i| full(i)).map(|i| bright[i]);
    let low = used().fold(1., f32::min);
    let high = used().fold(0., f32::max);
    let range = (high - low).max(0.02);
    // Almost even pictures, such as snow, stay almost flat.
    let strength = rule.raise.abs() * (range * 3.).min(1.);
    let holes = !(0..n * n).all(full);
    let height: Vec<f32> = (0..n * n)
        .map(|i| {
            let h = 1. - (high - bright[i]) / range;
            let h = if rule.raise < 0. { 1. - h } else { h };
            if full(i) {
                1. - strength * (1. - h)
            } else {
                1.
            }
        })
        .collect();
    let at = |x: usize, y: usize| height[y % n * n + x % n];
    // Some resource packs draw a bright line around ores. That isn't a gem.
    let rim = |i: usize| [i % n, i / n].iter().any(|&v| v == 0 || v == n - 1);
    let spotted = |s: &Spots, i: usize| picked(s.pick, s.over, color(i)) > 0.5;
    let framed = n > 4
        && rule.spots.as_ref().is_some_and(|s| {
            let share = |on_rim: bool| {
                let all = (0..n * n).filter(|&i| rim(i) == on_rim);
                let (mut some, mut whole) = (0, 0);
                for i in all {
                    whole += 1;
                    some += usize::from(spotted(s, i));
                }
                some as f32 / whole as f32
            };
            share(true) > 0.8 && share(false) < 0.6
        });
    let (mut bumps, mut made) = (Vec::new(), Vec::new());
    // The same slope looks as steep on a finer picture.
    let fine = n as f32 / 16.;
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let h = at(x, y);
            let (left, right) = (at(x + n - 1, y), at(x + 1, y));
            let (up, down) = (at(x, y + n - 1), at(x, y + 1));
            let slope = [(left - right) * fine, (up - down) * fine];
            let long = (slope[0].powi(2) + slope[1].powi(2) + 1.).sqrt();
            let around = (left + right + up + down) / 4.;
            bumps.extend([
                byte(slope[0] / long * 0.5 + 0.5),
                byte(slope[1] / long * 0.5 + 0.5),
                byte(1. - (around - h).max(0.) * 0.9),
                // Leaves and fences are thin. Nothing can sink into them.
                if holes { 255 } else { byte(h).max(1) },
            ]);
            let mut m = matter(rule.base(), bright[i]);
            if let Some(s) = &rule.spots
                && spotted(s, i)
                && !(framed && rim(i))
            {
                m = matter(s.matter, bright[i]);
            }
            made.extend(m);
        }
    }
    Maps {
        bumps,
        matter: made,
    }
}

/// A resource pack's own maps, in place of parts of the worked out ones. Both
/// are as large as the picture.
pub fn given(maps: &mut Maps, normal: Option<&[u8]>, shine: Option<&[u8]>) {
    if let Some(normal) = normal {
        maps.bumps.copy_from_slice(normal);
        for p in maps.bumps.as_chunks_mut::<4>().0 {
            // Packs without heights leave this empty.
            if p[3] == 0 {
                p[3] = 255;
            }
        }
    }
    if let Some(shine) = shine {
        maps.matter.copy_from_slice(shine);
        for p in maps.matter.as_chunks_mut::<4>().0 {
            // In LabPBR, 255 means no glow.
            p[3] = if p[3] == 255 { 0 } else { p[3] / 2 };
        }
    }
}

fn direction(x: u8, y: u8) -> [f32; 3] {
    let [x, y] = [x, y].map(|v| f32::from(v) / 127.5 - 1.);
    [x, y, (1. - x * x - y * y).max(0.).sqrt()]
}
/// Half the size. Uneven directions turn into roughness, so that distant
/// surfaces don't sparkle.
pub fn halved(maps: &Maps, edge: u32) -> Maps {
    let old = edge as usize;
    let n = old / 2;
    let (mut bumps, mut matter) = (Vec::new(), Vec::new());
    for y in 0..n {
        for x in 0..n {
            let four =
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| ((y * 2 + j) * old + x * 2 + i) * 4);
            let average = |list: &[u8], c: usize| {
                (four.iter().map(|&i| u32::from(list[i + c])).sum::<u32>() / 4) as u8
            };
            let mut sum = [0.; 3];
            for i in four {
                let d = direction(maps.bumps[i], maps.bumps[i + 1]);
                sum = [0, 1, 2].map(|k| sum[k] + d[k] / 4.);
            }
            let long = sum.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.01);
            bumps.extend([
                byte(sum[0] / long * 0.5 + 0.5),
                byte(sum[1] / long * 0.5 + 0.5),
                average(&maps.bumps, 2),
                average(&maps.bumps, 3),
            ]);
            // Codes can't be averaged, so the kind that covers most counts.
            let shared = |c: usize, special: u8| {
                let mut kinds = four.map(|i| maps.matter[i + c]);
                kinds.sort_unstable();
                let first = kinds.partition_point(|&k| k < special);
                match first {
                    0..=1 => kinds[2],
                    2 => kinds[3],
                    3 => mean(kinds[0], kinds[2]),
                    _ => average(&maps.matter, c),
                }
            };
            let rough = (1. - f32::from(average(&maps.matter, 0)) / 255.).powi(2);
            let rough = (rough * rough + (1. - long) * 0.5).sqrt().min(1.);
            matter.extend([
                byte(1. - rough.sqrt()),
                shared(1, 230),
                shared(2, 65),
                average(&maps.matter, 3),
            ]);
        }
    }
    Maps { bumps, matter }
}

/// The held item, as numbers for `game.wgsl`.
pub fn held(rule: &Rule) -> [[f32; 4]; 2] {
    let code = |m: Matter| {
        let code = m.metal.code().unwrap_or(byte(m.shine).min(229));
        f32::from(code) / 255.
    };
    let base = rule.base();
    let (spots, pick) = match &rule.spots {
        Some(s) => (
            [s.matter.rough, code(s.matter), s.matter.glow, s.over],
            s.pick as u8 + 1,
        ),
        None => ([0.; 4], 0),
    };
    [[base.rough, code(base), base.glow, f32::from(pick)], spots]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_find_their_most_exact_rule() {
        let rule = |rough| Rule {
            rough,
            ..Default::default()
        };
        let rules = Rules(vec![
            ("*_ore".into(), rule(0.1)),
            ("iron_*".into(), rule(0.2)),
            ("iron_ore".into(), rule(0.3)),
            ("*".into(), rule(0.4)),
        ]);
        let of = |name| rules.of(name).rough;
        assert_eq!(of("gold_ore"), 0.1);
        assert_eq!(of("iron_ore"), 0.3);
        assert_eq!(of("iron_block"), 0.2);
        assert_eq!(of("dirt"), 0.4);
        assert_eq!(Rules::default().of("dirt"), Rule::default());
        assert!(fits("a*b*c", "axxbc") && !fits("a*b*c", "axxcb"));
    }

    #[test]
    fn a_line_around_an_ore_is_no_gem() {
        let rule = Rule {
            spots: Some(Spots {
                pick: Pick::Vivid,
                over: 0.3,
                matter: Matter {
                    glow: 4.,
                    ..Default::default()
                },
            }),
            ..Default::default()
        };
        let glows = |pixel: &dyn Fn(usize, usize) -> bool| -> Vec<u8> {
            let pixels: Vec<u8> = (0..256)
                .flat_map(|i| match pixel(i % 16, i / 16) {
                    true => [20, 220, 230, 255],
                    false => [120, 120, 120, 255],
                })
                .collect();
            let maps = made(&rule, 16, &pixels);
            maps.matter.iter().skip(3).step_by(4).copied().collect()
        };
        let gem = |x: usize, y: usize| (6..9).contains(&x) && (6..9).contains(&y);
        let line = |x: usize, y: usize| [x, y].iter().any(|v| [0, 15].contains(v));
        let framed = glows(&|x, y| gem(x, y) || line(x, y));
        assert_eq!((framed[0], framed[7 * 16 + 7] > 0), (0, true));
        // A block of gems glows to its edges.
        assert!(glows(&|_, _| true).iter().all(|g| *g > 0));
    }

    #[test]
    fn gems_shine_and_their_stone_does_not() {
        let spots = Spots {
            pick: Pick::Vivid,
            over: 0.3,
            matter: Matter {
                rough: 0.1,
                vary: 0.,
                metal: Metal::Gold,
                ..Default::default()
            },
        };
        let rule = Rule {
            spots: Some(spots),
            ..Default::default()
        };
        let gray = [120, 120, 120, 255];
        let gem = [240, 200, 40, 255];
        let maps = made(&rule, 2, &[gray, gray, gray, gem].concat());
        assert!(maps.matter[0] < 40 && maps.matter[1] < 20);
        assert!(maps.matter[12] > 150 && maps.matter[13] == 231);
        // The gem is brighter, so it stands out and leans the stone toward it.
        assert!(maps.bumps[15] == 255 && maps.bumps[3] < 200);
        // Half of a picture with one gem is still mostly stone.
        assert!(halved(&maps, 2).matter[1] < 20);
    }

    #[test]
    fn slopes_face_away_from_what_is_higher() {
        // Bright on the right half of a 4 pixel wide picture.
        let row = [[20_u8, 20, 20, 255], [20, 20, 20, 255], [250; 4], [250; 4]].concat();
        let maps = made(&Rule::default(), 4, &row.repeat(4));
        // Next to the edge, the lower pixel leans left, away from the high one.
        assert!(maps.bumps[4] < 120, "{}", maps.bumps[4]);
        assert_eq!(maps.bumps[5], 128);
        let flat = made(&Rule::default(), 4, &[90, 90, 90, 255].repeat(16));
        assert!(
            flat.bumps
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [128, 128, 255, 255])
        );
    }

    #[test]
    fn packs_bring_their_own_maps() {
        let mut maps = made(&Rule::default(), 1, &[9, 9, 9, 255]);
        given(
            &mut maps,
            Some(&[10, 20, 200, 0]),
            Some(&[250, 230, 0, 255]),
        );
        assert_eq!(maps.bumps, [10, 20, 200, 255]);
        assert_eq!(maps.matter, [250, 230, 0, 0]);
    }

    #[test]
    fn uneven_ground_gets_rougher_with_distance() {
        let up = [60, 128, 255, 255];
        let down = [196, 128, 255, 255];
        let maps = Maps {
            bumps: [up, down, down, up].concat(),
            matter: [230, 230, 0, 0].repeat(4),
        };
        let half = halved(&maps, 2);
        assert!(half.bumps[0].abs_diff(128) < 3);
        assert!(half.matter[0] < 200 && half.matter[1] == 230);
    }
}
