//! The start screen: a lantern in the dark, the bird, the name, and then the light opens
//! onto what comes next. The launcher and the game show the same one.
use super::{POSES, chance, dither, hex, mix, noise, pose, round};
use crate::theme::Picture;
use std::f64::consts::PI;

/// Lengths of time are in seconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Start {
    /// How long it shows already.
    pub time: f64,
    /// Keeps the bird and the stars moving. The flight uses the same.
    pub clock: f64,
    /// How much is loaded, from 0 to 1.
    pub load: f64,
    /// How long everything has been there. 0 while it loads.
    pub end: f64,
    /// Where the bird flies in the end, across the picture and down. From 0 to 1.
    pub to: [f64; 2],
    /// Whether the scene behind has a bird of its own that takes over.
    pub joins: bool,
    pub still: bool,
    /// Goes out without the flight, since what comes next has a bird and a light already.
    pub fades: bool,
}
/// When the light starts to open, and when nothing of the start screen is left.
pub const OPENS: f64 = 1.75;
pub const OVER: f64 = 2.95;
/// When it begins to go out instead.
const FADES: f64 = 1.4;

impl Start {
    /// How far the light has opened, from 0 to 1.
    pub fn open(&self) -> f64 {
        if self.still {
            part(self.end, 0.9, 1.3)
        } else if self.fades {
            part(self.end, FADES, FADES + 0.5)
        } else {
            part(self.end, OPENS, OPENS + 0.95)
        }
    }
    /// Where the middle of the bird is, in cells.
    pub fn bird(&self, [w, h]: [u32; 2]) -> [f64; 2] {
        let ([w, h], e) = ([w, h].map(f64::from), self.end);
        let all = 62. + f64::from(wide() * big(w));
        let aside = if self.still {
            f64::from(self.end > 0.)
        } else {
            ease(part(e, 0.2, 0.7))
        };
        let (x, y) = (w / 2. + (27. - all / 2.) * aside, h * 0.42);
        if self.still || self.fades {
            return [x, y];
        }
        let long = if self.joins { 1.15 } else { 0.9 };
        let fly = ease(part(e, OPENS - 0.15, OPENS + long));
        let dip = (part(e, OPENS - 0.35, OPENS + 0.1) * PI).sin() * 5.;
        [
            x + (self.to[0] * w - x) * fly,
            y + (self.to[1] * h - y) * fly + dip,
        ]
    }
}

fn part(t: f64, a: f64, b: f64) -> f64 {
    ((t - a) / (b - a)).clamp(0., 1.)
}
fn ease(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}
fn big(w: f64) -> i32 {
    if w < 230. { 1 } else { 2 }
}
fn letters(text: &str) -> impl Iterator<Item = (i32, Option<&'static [u16; 12]>)> {
    let mut x = 0;
    text.chars().map(move |c| {
        let one = LETTERS.iter().find(|l| l.0 == c);
        let at = x;
        x += one.map_or(4, |l| l.1);
        (at, one.map(|l| &l.2))
    })
}
fn long(text: &str) -> i32 {
    let widths = text.chars().map(|c| LETTERS.iter().find(|l| l.0 == c));
    widths.map(|l| l.map_or(4, |l| l.1)).sum()
}
const NAME: &str = "Kestrel";
fn wide() -> i32 {
    long(NAME)
}

/// `note` says what is taking so long. Cells the light has opened are clear.
pub fn start([w, h]: [u32; 2], s: Start, note: &str) -> Picture {
    let Start {
        time: t,
        clock,
        load,
        end: e,
        still,
        fades,
        ..
    } = s;
    let ([wide_f, high], [wi, hi]) = ([w, h].map(f64::from), [w, h].map(|n| n as i32));
    let drift = |n: f64| if still { 0. } else { n };
    let (ink, warm, cream) = (hex(0x0f141b), hex(0xffc46b), hex(0xf2e6cf));
    // Six steps of light, never a smooth glow.
    let steps = [0., 0.1, 0.2, 0.3, 0.4, 0.5].map(|n| mix(ink, warm, n));
    let (wake, open) = (part(t, 0.15, 0.75), s.open());
    let beat = (clock * 9.).sin();
    let which = match beat {
        _ if still => 0,
        b if b > 0.35 => 2,
        b if b > -0.35 => 1,
        _ => 0,
    };
    let pose = &POSES.get_or_init(|| [1.7, 1.42, 1.12].map(pose))[which];
    let [x, y] = s.bird([w, h]);
    let bx = round(x - 27. + drift((clock * 0.6).sin() * 3.));
    let by = round(y - 22. + drift((clock * 1.3).sin() * 2.));
    let (lx, ly) = (bx + 27, by + pose.low + 5);
    let flick = if wake < 1. && !still && (t * 47.).sin() <= -0.2 {
        0.55
    } else {
        1.
    };
    let flare = drift((part(e, 0., 0.5) * PI).sin() * 0.25);
    let glow = high * (0.16 + 0.2 * load + 0.1 * ease(part(e, 0., 0.8))) * ease(wake) * flick;
    let glow = (glow * (1. + flare + drift((clock * 5.).sin() * 0.02))).max(1.);
    let fades = still || fades;
    let hole = if fades {
        0.
    } else {
        open.powf(2.2) * wide_f.hypot(high) * 1.4
    };

    let ground: Vec<f64> = (0..wi)
        .map(|x| {
            let g = (f64::from(x) + drift(clock * 14.)).floor();
            let n = (g / 9.).floor();
            let tree = if chance(n, 31.) > 0.35 {
                (7. + chance(n, 8.) * 9. - (g - n * 9. - 4.).abs() * 3.2).max(0.)
            } else {
                0.
            };
            high * 0.86 - noise(g / 26., 5.) * high * 0.11 - tree
        })
        .collect();
    let mut rgba = vec![0; (w * h * 4) as usize];
    for (i, cell) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % w) as i32, (i as u32 / w) as i32);
        let (far, step) = (f64::from(x - lx).hypot(f64::from(y - ly)), dither(x, y));
        let edge = far + (step - 0.5) * 26.;
        if if fades {
            open > step
        } else {
            hole > 0. && edge < hole
        } {
            continue;
        }
        let mut color = steps[0];
        if far < glow {
            color = steps[(((1. - far / glow).powf(1.5) * 5. + step) as usize).min(5)];
        }
        if f64::from(y) > ground[x as usize] {
            color = [10., 13., 19.];
        }
        if hole > 0. && far - hole < 14. + (step - 0.5) * 26. {
            color = if step > 0.5 { warm } else { [201., 143., 62.] };
        }
        let [r, g, b] = color.map(|c| c as u8);
        *cell = [r, g, b, 255];
    }
    // `over` also paints where the light has opened already.
    let mut dot = |x: i32, y: i32, color: super::Rgb, over: bool| {
        if x < 0 || y < 0 || x >= wi || y >= hi {
            return;
        }
        let i = ((y * wi + x) * 4) as usize;
        if over || rgba[i + 3] != 0 {
            let [r, g, b] = color.map(|c| c as u8);
            rgba[i..i + 4].copy_from_slice(&[r, g, b, 255]);
        }
    };
    // Stars pass slowly, sparks leave the lantern.
    for i in 0..wi / 9 {
        let i = f64::from(i);
        if (clock * 1.5 + i * 2.4).sin() > -0.6 {
            let x = chance(i, 1.) * wide_f - drift(clock * (1. + chance(i, 3.) * 3.));
            let color = mix(ink, hex(0x7f9bb8), (0.25 + chance(i, 4.) * 0.5) * wake);
            dot(
                round(x.rem_euclid(wide_f)),
                round(chance(i, 2.) * high * 0.62),
                color,
                false,
            );
        }
    }
    for i in (0..16).map(f64::from).filter(|_| !still && wake > 0.9) {
        let f = (clock * (0.35 + chance(i, 7.) * 0.4) + chance(i, 8.)).fract();
        if f > 0.06 {
            let x = f64::from(lx) - f * (30. + chance(i, 9.) * 60.);
            let y = f64::from(ly) - f * f * 34. + (clock * 4. + i).sin() * 3.;
            let color = if f < 0.35 {
                0xffc46b
            } else if f < 0.7 {
                0xc97834
            } else {
                0x783e24
            };
            dot(round(x), round(y), hex(color), false);
        }
    }
    // A letter of the name comes up through the pattern, still warm, and cools down.
    let (k, middle) = (big(wide_f), round(high * 0.42));
    let left = round(wide_f / 2. - f64::from(62 + wide() * k) / 2.) + 62;
    for (n, (at, rows)) in letters(NAME).enumerate() {
        let late = n as f64 * 0.075;
        let there = if still {
            f64::from(e > 0.)
        } else {
            part(e, 0.38 + late, 0.62 + late)
        };
        let cold = if still {
            1.
        } else {
            part(e, 0.6 + late, 1.1 + late)
        };
        let up = round((1. - ease(there)) * 9.) + middle + 6 - 10 * k;
        for (y, row) in rows.into_iter().flatten().enumerate() {
            for (x, y) in (0..16 * k).flat_map(|x| (0..k).map(move |j| (x, y as i32 * k + j))) {
                if row >> (x / k) & 1 == 1 && there > dither(x, y) * 0.95 {
                    dot(left + at * k + x, up + y, mix(warm, cream, cold), false);
                }
            }
        }
    }
    // The bar closes from both ends once everything is there.
    let shut = 1. - ease(part(e, 0.05, 0.3));
    let (half, bar) = (round(32. * shut * ease(part(t, 0.45, 0.8))), middle + 42);
    let full = round(f64::from(half * 2) * load);
    for x in 0..half * 2 {
        let color = if x < full { warm } else { hex(0x27323f) };
        for y in 0..2 {
            dot(wi / 2 - half + x, bar + y, color, false);
        }
    }
    if half > 0 && load > 0. && load < 1. {
        for y in -1..3 {
            dot(wi / 2 - half + full, bar + y, hex(0xfff1cc), false);
        }
    }
    let first = wi / 2 - long(note) / 2;
    for (at, rows) in letters(note) {
        for (y, row) in rows.into_iter().flatten().enumerate() {
            for x in (0..16).filter(|x| row >> x & 1 == 1) {
                dot(first + at + x, bar + 9 + y as i32, hex(0x7f8f9e), false);
            }
        }
    }
    // The bird comes out of the dark with the light, until the scene has its own.
    if !(s.joins && hole > 70.) {
        let seen = part(t, 0.3, 0.7);
        for (x, y, color) in &pose.dots {
            if seen > dither(*x, *y) * 0.98 {
                dot(
                    bx + x,
                    by + y,
                    mix(ink, hex(*color), 0.35 + 0.65 * seen),
                    !fades,
                );
            }
        }
        let mut block = |color: u32, x: i32, y: i32, w: i32, h: i32| {
            for (x, y) in (x..x + w).flat_map(|x| (y..y + h).map(move |y| (x, y))) {
                dot(x, y, hex(color), !fades);
            }
        };
        if wake > 0. {
            block(0x2b3036, lx, by + pose.low + 1, 1, 2);
            block(0x2b3036, lx - 3, ly - 2, 7, 1);
            block(0x2b3036, lx - 3, ly + 5, 7, 1);
            block(
                if flick < 1. { 0xc98f3e } else { 0xfff1cc },
                lx - 2,
                ly - 1,
                5,
                6,
            );
            block(0xffc46b, lx - 3, ly - 1, 1, 6);
            block(0xffc46b, lx + 3, ly - 1, 1, 6);
            block(0xffc46b, lx, ly + 2, 1, 3);
        }
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

/// The letters that the start screen needs, from Jersey 10: how far each one goes and its
/// rows from the top, with the lowest bit on the left. Nothing else can draw text yet.
#[rustfmt::skip]
const LETTERS: [(char, i32, [u16; 12]); 21] = [
    ('K', 7, [0x33, 0x33, 0x33, 0x1b, 0xf, 0x1f, 0x3b, 0x33, 0x33, 0x33, 0x0, 0x0]),
    ('L', 6, [0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x1f, 0x1f, 0x0, 0x0]),
    ('O', 8, [0x3e, 0x7f, 0x77, 0x63, 0x63, 0x63, 0x63, 0x77, 0x7f, 0x3e, 0x0, 0x0]),
    ('S', 8, [0x3e, 0x7f, 0x63, 0x3, 0x3f, 0x7e, 0x60, 0x63, 0x7f, 0x3e, 0x0, 0x0]),
    ('a', 8, [0x0, 0x0, 0x3e, 0x7f, 0x60, 0x7e, 0x7f, 0x63, 0x7f, 0x6e, 0x0, 0x0]),
    ('d', 8, [0x60, 0x60, 0x7e, 0x7f, 0x63, 0x63, 0x63, 0x63, 0x7f, 0x6e, 0x0, 0x0]),
    ('e', 8, [0x0, 0x0, 0x3e, 0x7f, 0x63, 0x7f, 0x7f, 0x3, 0x7f, 0x3e, 0x0, 0x0]),
    ('g', 8, [0x0, 0x0, 0x7e, 0x7f, 0x63, 0x63, 0x63, 0x7f, 0x6e, 0x60, 0x7f, 0x3e]),
    ('h', 8, [0x3, 0x3, 0x3b, 0x7f, 0x63, 0x63, 0x63, 0x63, 0x63, 0x63, 0x0, 0x0]),
    ('i', 3, [0x3, 0x3, 0x0, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x0, 0x0]),
    ('l', 3, [0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x3, 0x0, 0x0]),
    ('m', 11, [0x0, 0x0, 0x19b, 0x3ff, 0x333, 0x333, 0x333, 0x333, 0x333, 0x333, 0x0, 0x0]),
    ('n', 8, [0x0, 0x0, 0x3b, 0x7f, 0x63, 0x63, 0x63, 0x63, 0x63, 0x63, 0x0, 0x0]),
    ('o', 8, [0x0, 0x0, 0x3e, 0x7f, 0x63, 0x63, 0x63, 0x63, 0x7f, 0x3e, 0x0, 0x0]),
    ('p', 8, [0x0, 0x0, 0x3b, 0x7f, 0x63, 0x63, 0x63, 0x63, 0x7f, 0x3f, 0x3, 0x3]),
    ('r', 7, [0x0, 0x0, 0x1b, 0x3f, 0x17, 0x3, 0x3, 0x3, 0x3, 0x3, 0x0, 0x0]),
    ('s', 7, [0x0, 0x0, 0x1e, 0x3f, 0x3, 0x1f, 0x3e, 0x30, 0x3f, 0x1e, 0x0, 0x0]),
    ('t', 6, [0x4, 0x6, 0x6, 0x1f, 0x1f, 0x6, 0x6, 0x6, 0x1e, 0x1c, 0x0, 0x0]),
    ('u', 8, [0x0, 0x0, 0x63, 0x63, 0x63, 0x63, 0x63, 0x63, 0x7f, 0x6e, 0x0, 0x0]),
    ('x', 8, [0x0, 0x0, 0x63, 0x77, 0x3e, 0x1c, 0x3e, 0x77, 0x63, 0x63, 0x0, 0x0]),
    ('y', 7, [0x0, 0x0, 0x33, 0x33, 0x33, 0x33, 0x37, 0x3e, 0x1c, 0xe, 0x7, 0x3]),
];

#[test]
fn the_start_ends_with_nothing_left() {
    for [still, fades] in [[false; 2], [true, false], [false, true]] {
        let mut s = Start {
            time: 0.1,
            load: 0.,
            still,
            fades,
            to: [1.12, -0.4],
            ..Start::default()
        };
        let clear = |p: Picture| {
            p.rgba
                .iter()
                .skip(3)
                .step_by(4)
                .filter(|a| **a == 0)
                .count()
        };
        assert_eq!(clear(start([420, 236], s, "Loading sounds")), 0);
        (s.time, s.load, s.end) = (5., 1., 1.);
        assert!(clear(start([420, 236], s, "")) < 420 * 236 / 2);
        s.end = OVER;
        assert_eq!(clear(start([420, 236], s, "")), 420 * 236);
    }
}
