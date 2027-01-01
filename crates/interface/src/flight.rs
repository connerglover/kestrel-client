//! The picture behind the launcher's Home, and behind the main menu where no world shows:
//! one flight over the land that lasts as long as the day does.
//!
//! The hour sets the light, the seconds move the bird, and the days since 1970 set the
//! moon. It is the same scene as `branding/source/scene.js`, so change both together.
use crate::theme::Picture;
mod start;
pub use start::{OPENS, OVER, Start, start};
use std::{
    sync::{Arc, LazyLock, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

type Rgb = [f64; 3];
/// Hour, the sky from top to horizon, the light on edges, and the darkest ground.
type Stop = (f64, [u32; 6], u32, u32);
const DARK: [u32; 6] = [0x080d1a, 0x0c1424, 0x121d32, 0x1a2942, 0x243651, 0x31465f];
const BLUE: [u32; 6] = [0x4a80ac, 0x6496bb, 0x80abc8, 0x9ec1d3, 0xbdd5da, 0xdce7de];
const DAWN: [u32; 6] = [0x2d4763, 0x486884, 0x7490a0, 0xb0aba0, 0xe0b48a, 0xf4c78e];
const DUSK: [u32; 6] = [0x2a2c50, 0x4e3d66, 0x84506c, 0xbd5f56, 0xdf8248, 0xf6b462];
const HOURS: [Stop; 8] = [
    (0., DARK, 0x7f9bb8, 0x070c15),
    (4.8, DARK, 0x7f9bb8, 0x070c15),
    (6.4, DAWN, 0xffd9a0, 0x14232a),
    (8.6, BLUE, 0xf2e6cf, 0x1d3a38),
    (15.8, BLUE, 0xf2e6cf, 0x1d3a38),
    (18.4, DUSK, 0xffb673, 0x1b1a28),
    (20.4, DARK, 0x7f9bb8, 0x070c15),
    (24., DARK, 0x7f9bb8, 0x070c15),
];
const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
/// The logo, as curves from one point to the next. A straight side is a flat curve.
const MARK: [[[f64; 2]; 3]; 6] = [
    [[7., 6.], [10., 8.], [13., 12.]],
    [[16., 8.], [19., 6.], [25., 6.]],
    [[22., 12.], [19., 15.], [15.5, 16.]],
    [[15.5, 16.], [13., 24.], [13., 24.]],
    [[13., 24.], [10.5, 16.], [10.5, 16.]],
    [[7., 15.], [4., 12.], [1., 6.]],
];

fn hex(c: u32) -> Rgb {
    [c >> 16, c >> 8, c].map(|n| f64::from(n & 255))
}
fn round(n: f64) -> i32 {
    (n + 0.5).floor() as i32
}
fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| f64::from(round(a[i] + (b[i] - a[i]) * t)))
}
fn dither(x: i32, y: i32) -> f64 {
    (f64::from(BAYER[((y & 3) * 4 + (x & 3)) as usize]) + 0.5) / 16.
}
fn chance(i: f64, seed: f64) -> f64 {
    let v = (i * 127.1 + seed * 311.7).sin() * 43758.5;
    v - v.floor()
}
fn noise(x: f64, seed: f64) -> f64 {
    let (i, t) = (x.floor(), x - x.floor());
    chance(i, seed) * (1. - t) + chance(i + 1., seed) * t
}

/// When it is, for the picture.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub hour: f64,
    seconds: f64,
    days: f64,
}
impl Moment {
    pub fn now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let since = since.map_or(0., |d| d.as_secs_f64());
        let t = crate::clock::local();
        Self {
            hour: f64::from(t.hour) + f64::from(t.minute) / 60. + f64::from(t.second) / 3600.,
            // Since a fixed day, so that midnight isn't a jump.
            seconds: (since - 1_767_225_600.).max(0.),
            days: since / 86400.,
        }
    }
    /// What keeps the bird moving.
    pub fn clock(&self) -> f64 {
        self.seconds
    }
    /// The same day at another hour.
    pub fn at(self, hour: f64) -> Self {
        Self { hour, ..self }
    }
}
struct Light {
    sky: [Rgb; 6],
    light: Rgb,
    ground: Rgb,
    night: f64,
}
fn at(hour: f64) -> Light {
    let i = HOURS.iter().rposition(|h| h.0 <= hour).unwrap_or(0).min(6);
    let (a, b) = (&HOURS[i], &HOURS[i + 1]);
    let t = (hour - a.0) / (b.0 - a.0);
    let blend = |p, q| mix(hex(p), hex(q), t);
    let night = if hour < 12. { 6. - hour } else { hour - 19. } / 1.2;
    Light {
        sky: [0, 1, 2, 3, 4, 5].map(|n| blend(a.1[n], b.1[n])),
        light: blend(a.2, b.2),
        ground: blend(a.3, b.3),
        night: night.clamp(0., 1.),
    }
}

/// The bird with its wings up, halfway or level.
struct Pose {
    low: i32,
    dots: Vec<(i32, i32, u32)>,
}
fn pose(tall: f64) -> Pose {
    let mut line = vec![[1., 6.]];
    for [b, c, d] in MARK {
        let a = line[line.len() - 1];
        for n in 1..=16 {
            let (t, u) = (f64::from(n) / 16., 1. - f64::from(n) / 16.);
            line.push([0, 1].map(|i| {
                a[i] * u * u * u + 3. * b[i] * t * u * u + 3. * c[i] * t * t * u + d[i] * t * t * t
            }));
        }
    }
    let line: Vec<_> = line
        .iter()
        .map(|[x, y]| [1. + 2. * x, (1.7 - tall) * 9. + tall * y])
        .collect();
    let inside = |x: f64, y: f64| {
        let sides = line.windows(2).filter(|s| {
            let ([x0, y0], [x1, y1]) = (s[0], s[1]);
            (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0
        });
        sides.count() % 2 == 1
    };
    let all = (0..50).flat_map(|y| (0..54).map(move |x| (x, y)));
    let all = all.filter(|(x, y)| inside(f64::from(*x) + 0.5, f64::from(*y) + 0.5));
    let all: Vec<_> = all.collect();
    let low = all.iter().map(|p| p.1).max().unwrap_or(1);
    let color = |x: i32, y: i32| {
        let (e, h) = ((f64::from(x) - 26.5).abs(), f64::from(y) / f64::from(low));
        match () {
            () if e > 17. => 0x3b2c2a,
            () if e > 4. && (x + y) % 5 != 0 => 0xbd5f31,
            () if e > 4. => 0x8f4422,
            () if h < 0.62 => 0x6d8798,
            () if h < 0.85 => 0xf2e6cf,
            () => 0x2b3036,
        }
    };
    let dots = all.into_iter().map(|(x, y)| (x, y, color(x, y))).collect();
    Pose { low, dots }
}

struct Canvas {
    w: i32,
    h: i32,
    rgba: Vec<u8>,
}
impl Canvas {
    fn new([w, h]: [i32; 2]) -> Self {
        let rgba = vec![255; (w * h * 4) as usize];
        Self { w, h, rgba }
    }
    fn rect(&mut self, color: Rgb, x: i32, y: i32, w: i32, h: i32) {
        let [r, g, b] = color.map(|c| c as u8);
        let (left, right) = (x.max(0), (x + w).min(self.w));
        for y in y.max(0)..(y + h).min(self.h) {
            for x in left..right {
                let i = ((y * self.w + x) * 4) as usize;
                self.rgba[i..i + 3].copy_from_slice(&[r, g, b]);
            }
        }
    }
}

pub struct Flight {
    size: [i32; 2],
    /// The sky with its stars, and the hour it is for.
    sky: Canvas,
    made: f64,
    /// Whether cherry trees grow there instead of pines, as for Minecraft 26.4.1.
    pub cherry: bool,
}
impl Flight {
    pub fn new(size: [u32; 2]) -> Self {
        let size = size.map(|n| n.clamp(1, 4096) as i32);
        Self {
            size,
            sky: Canvas::new(size),
            made: -1.,
            cherry: false,
        }
    }
    pub fn size(&self) -> [u32; 2] {
        self.size.map(|n| n as u32)
    }
    fn make(&mut self, hour: f64, light: &Light) {
        let [w, h] = self.size;
        let horizon = (f64::from(h) * 0.7).round();
        for y in 0..h {
            let p = (f64::from(y) / horizon).min(1.) * 5.;
            let i = (p.floor() as usize).min(4);
            for x in 0..w {
                let above = p - i as f64 > dither(x, y);
                let color = light.sky[i + usize::from(above)];
                self.sky.rect(color, x, y, 1, 1);
            }
        }
        for i in 0..w * h / 420 {
            let i = f64::from(i);
            if light.night > chance(i, 5.) * 0.9 + 0.1 {
                let color = if chance(i, 6.) > 0.8 {
                    0xf2e6cf
                } else {
                    0x7f9bb8
                };
                let x = (chance(i, 1.) * f64::from(w)) as i32;
                let y = (chance(i, 2.) * horizon * 0.8) as i32;
                self.sky.rect(hex(color), x, y, 1, 1);
            }
        }
        self.made = hour;
    }

    /// `bird` and `sun` are places across the picture, from 0 to 1.
    pub fn draw(&mut self, when: Moment, bird: [f64; 2], sun: f64, still: bool) -> Picture {
        let Moment { hour, days, .. } = when;
        let light = at(hour);
        if (hour - self.made).abs() > 0.01 {
            self.make(hour, &light);
        }
        let t = if still { 20. } else { when.seconds };
        let [w, h] = self.size;
        let mut c = Canvas {
            w,
            h,
            rgba: self.sky.rgba.clone(),
        };
        heavens(&mut c, &light, hour, days, sun);
        clouds(&mut c, &light, t);
        hills(&mut c, &light, hour, t, self.cherry);
        grass(&mut c, &light, t, still);
        if self.cherry {
            petals(&mut c, &light, t);
        }
        self.bird(&mut c, &light, t, bird, still);
        Picture {
            width: w as u32,
            height: h as u32,
            rgba: c.rgba,
        }
    }
    /// The land without the bird, for whoever draws it elsewhere.
    pub fn land(&mut self, when: Moment, sun: f64, still: bool) -> Picture {
        self.draw(when, [-9., 0.], sun, still)
    }
    fn bird(&self, c: &mut Canvas, light: &Light, t: f64, bird: [f64; 2], still: bool) {
        let (w, h, night) = (f64::from(c.w), f64::from(c.h), light.night);
        let drift = |n: f64| if still { 0. } else { n };
        let beat = (t * 9.).sin();
        let poses = poses();
        let pose = &poses[match beat {
            _ if still => 0,
            b if b > 0.35 => 2,
            b if b > -0.35 => 1,
            _ => 0,
        }];
        let bx = round(w * bird[0] - 27. + drift((t * 0.6).sin() * 3.));
        let by = round(h * bird[1] - 22. + drift((t * 1.3).sin() * 2.));
        let (lx, ly) = (bx + 27, by + pose.low + 5);
        if night > 0. {
            // The lantern lights what is around it, in steps.
            let r = round(h * 0.4 * (1. + drift((t * 5.).sin() * 0.015)));
            let warm = hex(0xffc46b);
            for y in (ly - r).max(0)..(ly + r).min(c.h) {
                for x in (lx - r).max(0)..(lx + r).min(c.w) {
                    let far = f64::from(x - lx).hypot(f64::from(y - ly)) / f64::from(r);
                    if far >= 1. {
                        continue;
                    }
                    let steps = ((1. - far).powf(1.6) * 5. + dither(x, y)).floor();
                    let i = ((y * c.w + x) * 4) as usize;
                    for (v, warm) in c.rgba[i..i + 3].iter_mut().zip(warm) {
                        let was = f64::from(*v);
                        *v = (was + (warm - was) * steps / 5. * 0.55 * night).round() as u8;
                    }
                }
            }
        }
        for (x, y, color) in &pose.dots {
            let color = mix(hex(*color), hex(0x0c1220), night * 0.18);
            c.rect(color, bx + x, by + y, 1, 1);
        }
        let dark = night > 0.;
        c.rect(hex(0x2b3036), lx, by + pose.low + 1, 1, 2);
        c.rect(hex(0x2b3036), lx - 3, ly - 2, 7, 1);
        c.rect(hex(0x2b3036), lx - 3, ly + 5, 7, 1);
        let glass = if dark { 0xfff1cc } else { 0xd9a05a };
        c.rect(hex(glass), lx - 2, ly - 1, 5, 6);
        let flame = hex(if dark { 0xffc46b } else { 0x8f4422 });
        c.rect(flame, lx - 3, ly - 1, 1, 6);
        c.rect(flame, lx + 3, ly - 1, 1, 6);
        c.rect(flame, lx, ly + 2, 1, 3);
    }
}

/// The dark with the bird in it, whose lantern shows what is already there.
/// Lengths are in cells.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub time: f64,
    /// Where the middle of the bird is.
    pub bird: [f64; 2],
    /// Everything left of this is light, and so is a circle around the lantern.
    pub front: f64,
    pub circle: f64,
    /// How dark the rest is, from 0 to 1.
    pub dark: f64,
    /// Whether the lantern burns, from 0 to 1.
    pub lit: f64,
    /// It opens onto what is behind it, from the middle out. From 0 to 1.
    pub open: f64,
    pub still: bool,
}
/// Every cell is dark or not. The edge is a pattern, never a blur.
pub fn way([w, h]: [u32; 2], way: Way, land: Option<&Picture>) -> Picture {
    let Way { time: t, lit, .. } = way;
    let [wide, high] = [w, h].map(f64::from);
    let drift = |n: f64| if way.still { 0. } else { n };
    let beat = (t * if lit < 0.5 { 5. } else { 9. }).sin();
    let which = match beat {
        _ if way.still => 0,
        b if b > 0.35 => 2,
        b if b > -0.35 => 1,
        _ => 0,
    };
    let pose = &poses()[which];
    let x0 = round(way.bird[0] - 27. + drift((t * 0.6).sin() * 2.));
    let y0 = round(way.bird[1] - 22. + drift((t * 1.3).sin() * 2.));
    let (lx, ly) = (x0 + 27, y0 + pose.low + 5);
    let hole = way.open.powf(1.6) * wide.hypot(high) * 0.62;
    let mut rgba = vec![0; (w * h * 4) as usize];
    let night = [15., 20., 27.];
    for (i, cell) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % w) as i32, (i as u32 / w) as i32);
        let (cx, cy, step) = (f64::from(x), f64::from(y), dither(x, y));
        if way.open > 0. {
            let far = (cx - wide / 2.).hypot(cy - high * 0.45);
            if way.open >= 1. || far + (step - 0.5) * 26. < hole {
                continue;
            }
        }
        let around = if way.circle > 0. {
            (1. - f64::from(x - lx).hypot(f64::from(y - ly)) / way.circle) * 2.
        } else {
            0.
        };
        let dark = ((way.front - cx) / 26. + 0.5).max(around) <= step;
        let below = land.and_then(|l| l.rgba.as_chunks::<4>().0.get(i));
        *cell = match below {
            Some(&[r, g, b, _]) if dark => {
                let was = [r, g, b].map(f64::from);
                let [r, g, b] = mix(was, night, way.dark).map(|c| c as u8);
                [r, g, b, 255]
            }
            Some(&below) => below,
            None if dark => [15, 20, 27, (way.dark * 255.) as u8],
            None => [0; 4],
        };
    }
    let mut dot = |color: Rgb, x: i32, y: i32, wide: i32, high: i32| {
        let [r, g, b] = color.map(|c| c as u8);
        for y in y.max(0)..(y + high).min(h as i32) {
            for x in x.max(0)..(x + wide).min(w as i32) {
                let i = ((y * w as i32 + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    };
    for (x, y, color) in &pose.dots {
        dot(
            mix(night, hex(*color), 0.5 + 0.5 * lit),
            x0 + x,
            y0 + y,
            1,
            1,
        );
    }
    let burns = lit > 0.5;
    dot(hex(0x2b3036), lx, y0 + pose.low + 1, 1, 2);
    dot(hex(0x2b3036), lx - 3, ly - 2, 7, 1);
    dot(hex(0x2b3036), lx - 3, ly + 5, 7, 1);
    dot(
        hex(if burns { 0xfff1cc } else { 0x27323f }),
        lx - 2,
        ly - 1,
        5,
        6,
    );
    let flame = hex(if burns { 0xffc46b } else { 0x3a4857 });
    dot(flame, lx - 3, ly - 1, 1, 6);
    dot(flame, lx + 3, ly - 1, 1, 6);
    dot(flame, lx, ly + 2, 1, 3);
    Picture {
        width: w,
        height: h,
        rgba,
    }
}
static POSES: LazyLock<RwLock<Arc<[Pose; 3]>>> = LazyLock::new(|| RwLock::new(Arc::new(bird())));
fn bird() -> [Pose; 3] {
    [1.7, 1.42, 1.12].map(pose)
}
fn poses() -> Arc<[Pose; 3]> {
    POSES.read().unwrap_or_else(|e| e.into_inner()).clone()
}
/// Who flies with the lantern from now on: a picture of three poses side by side, 54 by 50 each,
/// or the bird.
pub fn fly_with(pet: Option<&[u8]>) {
    let pet = pet.and_then(|png| crate::theme::decode(png).ok());
    let pet = pet.filter(|p| [p.width, p.height] == [162, 50]);
    let new = pet.map_or_else(bird, |p| {
        let cells = p.rgba.as_chunks::<4>().0;
        [0, 54, 108].map(|from| {
            let all = (0..50).flat_map(|y| (0..54).map(move |x| (x, y)));
            let dots = all.filter_map(|(x, y)| {
                let [r, g, b, a] = cells[y * 162 + from + x];
                let color = u32::from_be_bytes([0, r, g, b]);
                (a > 127).then_some((x as i32, y as i32, color))
            });
            let dots: Vec<_> = dots.collect();
            // The lantern hangs below the middle, not below the tip of a wing.
            let middle = dots.iter().filter(|d| (25..30).contains(&d.0));
            let low = middle.map(|d| d.1).max().unwrap_or(25);
            Pose { low, dots }
        })
    });
    *POSES.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(new);
}

/// The same view in each of the five shaders, from Competitive to Photoreal: an idea
/// of each, not what the game draws.
pub fn looks() -> [Picture; 5] {
    let when = Moment {
        hour: 16.5,
        days: 0.,
        seconds: 0.,
    };
    let plain = Flight::new([144, 72]).draw(when, [0.3, 0.42], 0.7, true);
    // How much contrast and color there is, and a tint.
    let treat = |contrast: f64, color: f64, tint: [f64; 3]| {
        let mut picture = plain.clone();
        for p in picture.rgba.as_chunks_mut::<4>().0 {
            let c = [0, 1, 2].map(|i| f64::from(p[i]));
            let gray = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
            for i in 0..3 {
                let v = gray + (c[i] - gray) * color;
                p[i] = (((v - 128.) * contrast + 128.) * tint[i]).clamp(0., 255.) as u8;
            }
        }
        picture
    };
    [
        treat(0.8, 0.85, [1.1; 3]),
        treat(0.94, 0.92, [1.; 3]),
        treat(1.12, 1.2, [1.03, 1., 0.97]),
        treat(1.25, 1.6, [1.08, 0.9, 1.04]),
        treat(1.25, 0.75, [0.98, 0.92, 0.86]),
    ]
}

/// The land of Minecraft 1.8.9 and that of 26.4.1, in the morning and without the bird.
pub fn lands() -> [Picture; 2] {
    [(false, 9.5), (true, 7.4)].map(|(cherry, hour)| {
        let when = Moment {
            hour,
            days: 0.,
            seconds: 0.,
        };
        let mut flight = Flight::new([152, 50]);
        flight.cherry = cherry;
        flight.land(when, 0.7, true)
    })
}

/// The sun from 5 to 20 o'clock, then the moon.
/// What hides the change to another place. It closes in cells, which are there or not.
/// `closed` goes from 0 to 1.
pub fn mist([w, h]: [u32; 2], closed: f64, dark: bool) -> Picture {
    let color = if dark { 0x0f141b } else { 0xdfe9f2 };
    let [r, g, b] = hex(color).map(|n| n as u8);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (across, down) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
            let edge = if dark {
                closed * 1.5 - (across - 0.6).hypot((down - 0.42) * 0.7)
            } else {
                let puff = chance(f64::from(x >> 3), f64::from(y >> 2));
                closed * 1.7 - 0.9 + (down + puff) * 0.3
            };
            let there = edge > dither(x as i32, y as i32) * 0.32;
            rgba.extend([r, g, b, if there { 255 } else { 0 }]);
        }
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

fn heavens(c: &mut Canvas, light: &Light, hour: f64, days: f64, sun: f64) {
    let horizon = (f64::from(c.h) * 0.7).round();
    let day = hour > 5. && hour < 20.;
    let run = if day {
        (hour - 5.) / 15.
    } else {
        (hour + 4.) % 24. / 9.
    };
    let x = round(f64::from(c.w) * (sun + (run - 0.5) * 0.3));
    let y = round(horizon * (1.02 - (run * std::f64::consts::PI).sin() * 0.86));
    let size = round(f64::from(c.h) / 9.).max(12) & !1;
    let rim = if day {
        mix(light.light, [255.; 3], 0.25)
    } else {
        hex(0xb9c6d2)
    };
    c.rect(rim, x, y, size, size);
    let face = hex(if day { 0xfff8e6 } else { 0xe8ecee });
    c.rect(face, x + 2, y + 2, size - 4, size - 4);
    if !day {
        c.rect(rim, x + 4, y + 4, 3, 3);
        c.rect(rim, x + size - 6, y + size - 7, 2, 3);
        // The dark part of the moon, from its real age: 0 is new, a half is full.
        let age = ((days - 10962.76) / 29.530588).rem_euclid(1.);
        let part = if age < 0.5 { age * 2. } else { 2. - age * 2. };
        let lit = round(f64::from(size) * part);
        let left = if age < 0.5 { x } else { x + lit };
        let shade = mix(light.sky[1], [185., 198., 210.], 0.16);
        c.rect(shade, left, y, size - lit, size);
    }
}

fn clouds(c: &mut Canvas, light: &Light, t: f64) {
    let pale = mix(light.sky[4], light.light, 0.55);
    let under = mix(light.sky[3], pale, 0.45);
    let wide = f64::from(c.w) + 60.;
    for i in 0..(f64::from(c.w) / 70.).ceil() as i32 {
        let n = f64::from(i);
        let w = 20 + (chance(n, 8.) * 24.) as i32;
        let y = round(f64::from(c.h) * (0.17 + f64::from(i % 3) * 0.09));
        let along = n * 74. + 30. - t * (0.3 + chance(n, 10.) * 0.4);
        let x = round(along.rem_euclid(wide)) - 50;
        c.rect(pale, x, y, w, 4);
        c.rect(pale, x + 6, y - 4, w / 2, 4);
        c.rect(under, x, y + 4, w, 2);
    }
}

/// One of the five rows of hills, from the horizon to the ground.
struct Row {
    base: f64,
    high: f64,
    wide: f64,
    step: i32,
    seed: f64,
    deep: f64,
    trees: f64,
    pace: f64,
}
#[rustfmt::skip]
const ROWS: [Row; 5] = [
    Row { base: 0.70, high: 48., wide: 58., step: 2, seed: 4., deep: 0.3, trees: 0., pace: 0.03 },
    Row { base: 0.755, high: 34., wide: 44., step: 2, seed: 12., deep: 0.47, trees: 0., pace: 0.1 },
    Row { base: 0.82, high: 27., wide: 36., step: 3, seed: 21., deep: 0.64, trees: 0.62, pace: 0.3 },
    Row { base: 0.905, high: 24., wide: 40., step: 4, seed: 33., deep: 0.8, trees: 0.58, pace: 0.8 },
    Row { base: 1.0, high: 22., wide: 70., step: 4, seed: 47., deep: 0.95, trees: 0.56, pace: 1.8 },
];
fn hills(c: &mut Canvas, light: &Light, hour: f64, t: f64, cherry: bool) {
    let (tall, ground) = (f64::from(c.h), light.ground);
    let k = tall / 170.;
    for (n, row) in ROWS.iter().enumerate() {
        let (n, step, seed) = (n as i32, row.step, row.seed);
        let go = (t * row.pace).floor() as i64;
        let color = mix(light.sky[5], ground, row.deep);
        let shine = if light.night > 0.5 {
            0.12
        } else {
            0.3 - f64::from(n) * 0.03
        };
        let edge = mix(color, light.light, shine);
        let top = |x: i64| {
            let x = x as f64 / row.wide / k;
            let hill = noise(x, seed) * 0.7 + noise(x * 2.7, seed + 9.) * 0.3;
            round((row.base * tall - row.high * k * hill) / f64::from(step)) * step
        };
        let mut sx = -((go % i64::from(step)) as i32);
        while sx < c.w {
            let x = i64::from(sx) + go;
            let h = top(x);
            c.rect(color, sx, h, step, c.h - h);
            c.rect(edge, sx, h, step, step / 2);
            if row.trees > 0. && noise(x as f64 * 1.37, seed + 3.) > row.trees {
                let high = 5 + (noise(x as f64, seed + 5.) * 5. * k) as i32;
                if cherry {
                    // A thin trunk under a wide crown, light on top.
                    let (u, top) = (round(f64::from(high) * 0.55).max(2), h - high * 2);
                    let pink = mix(hex(0xe79ac0), ground, 0.22 + light.night * 0.34);
                    let trunk = mix(hex(0x5b3a3a), ground, 0.5);
                    c.rect(trunk, sx, top + u, 2, h - top - u);
                    c.rect(
                        mix(pink, ground, 0.4),
                        sx - u - 1,
                        top + u / 2,
                        u * 2 + 4,
                        u,
                    );
                    c.rect(pink, sx - u + 1, top, u * 2, u);
                    c.rect(pink, sx - u - 1, top + u / 2, u * 2 + 3, (u / 4).max(1));
                } else {
                    let color = mix(color, ground, 0.45);
                    for j in 0..high {
                        let w = 1 + 2 * ((j + 1) / 2);
                        c.rect(color, sx + 1 - w / 2, h - high * 2 + j * 2, w, 2);
                    }
                }
            }
            sx += step;
        }
        // Cabins: a window lights up in the evening, goes out at bedtime, and some wake
        // before the sun.
        if n != 2 && n != 3 {
            continue;
        }
        for i in go.div_euclid(64) - 1..=(go + i64::from(c.w)) / 64 {
            let is = i as f64;
            if chance(is, seed) <= 0.45 {
                continue;
            }
            let x = i * 64 + (chance(is, seed + 1.) * 40.) as i64;
            let x = x.div_euclid(i64::from(step)) * i64::from(step);
            let (sx, m, h) = ((x - go) as i32, n * 3 - 1, top(x));
            let wall = mix(color, ground, 0.7);
            c.rect(wall, sx, h - m, m * 2, m + 6);
            for r in (0..=m).step_by(2) {
                c.rect(wall, sx - 1 + r, h - m - 2 - r, m * 2 + 2 - r * 2, 2);
            }
            c.rect(wall, sx + m * 2 - 4, h - m - n * 2 - 1, 2, n * 2);
            let who = chance(is, seed + 2.);
            let on = hour > 17.6 + who * 2.4 && hour < 21.4 + who * 2.5
                || who > 0.8 && hour < 1.5
                || who < 0.45 && hour > 4.9 + who && hour < 6.6;
            let window = if on {
                hex(0xffc46b)
            } else {
                mix(color, ground, 0.9)
            };
            c.rect(window, sx + 2, h - m + 2, 2, 3);
            if n == 3 {
                c.rect(window, sx + 8, h - m + 2, 2, 3);
            }
        }
    }
}

/// What the wind takes from the cherry trees.
fn petals(c: &mut Canvas, light: &Light, t: f64) {
    let (w, h) = (f64::from(c.w), f64::from(c.h));
    let color = mix(hex(0xf3b6d2), light.ground, light.night * 0.35);
    for i in 0..c.w / 9 {
        let i = f64::from(i);
        let pace = 6. + chance(i, 31.) * 9.;
        let x = (chance(i, 32.) * w - t * pace).rem_euclid(w);
        let y = h * 0.45 + chance(i, 33.) * h * 0.5 + (t * 0.8 + i).sin() * 4.;
        c.rect(color, x as i32, y as i32, 1, 1);
    }
}

fn grass(c: &mut Canvas, light: &Light, t: f64, still: bool) {
    for x in (0..c.w).step_by(3) {
        let on = f64::from(x / 3) + t.floor();
        let h = 3 + (noise(on, 77.) * 8.) as i32;
        let sway = if still {
            0
        } else {
            round((t * 1.8 + f64::from(x) * 0.09).sin())
        };
        let color = if chance(on * 3., 3.) > 0.5 {
            0xc98b4c
        } else {
            0x8f4422
        };
        let color = mix(hex(color), light.ground, 0.15 + light.night * 0.6);
        c.rect(color, x, c.h - h - 2, 1, h + 2);
        c.rect(color, x + sway, c.h - h - 4, 1, 3);
    }
}

#[test]
fn the_flight_never_jumps() {
    let mut flight = Flight::new([420, 263]);
    let mut paint = |hour: f64, seconds: f64| {
        let days = 20_800. + hour / 24.;
        let when = Moment {
            hour,
            seconds,
            days,
        };
        flight.draw(when, [0.34, 0.4], 0.52, false).rgba
    };
    let far = |a: &[u8], b: &[u8]| {
        let sum: u64 = a
            .iter()
            .zip(b)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        sum as f64 / a.len() as f64
    };
    // Two minutes change the light a little at every hour, and midnight is no exception.
    for minute in (0..24 * 60).step_by(10) {
        let hour = f64::from(minute) / 60.;
        let (a, b) = (paint(hour, 5e6), paint((hour + 1. / 30.) % 24., 5e6));
        assert!(far(&a, &b) < 4., "{hour}: {}", far(&a, &b));
    }
    assert!(far(&paint(0.5, 5e6), &paint(12., 5e6)) > 30.);
}

#[test]
fn cherry_trees_change_the_land_and_not_the_sky() {
    let [old, new] = lands();
    let row = 152 * 4;
    assert!(old.rgba != new.rgba && old.rgba.len() == row * 50);
    let pink = |p: &Picture| {
        let all = p.rgba.as_chunks::<4>().0.iter();
        all.filter(|c| c[0].min(c[2]) > c[1].saturating_add(15))
            .count()
    };
    assert!(pink(&new) > 100 && pink(&old) == 0, "{}", pink(&new));
}

#[test]
fn the_light_shows_what_it_has_passed() {
    let mut one = Way {
        time: 0.,
        bird: [100., 60.],
        front: 100.,
        circle: 0.,
        dark: 0.9,
        lit: 1.,
        open: 0.,
        still: true,
    };
    let dark = |p: &Picture, x: usize| p.rgba[(100 * 200 + x) * 4 + 3];
    let half = way([200, 110], one, None);
    assert_eq!([dark(&half, 10), dark(&half, 190)], [0, 229]);
    one.open = 1.;
    one.bird[1] = -200.;
    assert!(way([200, 110], one, None).rgba.iter().all(|c| *c == 0));
}
#[test]
fn mist_hides_nothing_or_everything_at_its_ends() {
    for dark in [false, true] {
        let there = |closed| {
            let picture = mist([64, 36], closed, dark);
            let all = picture.rgba.iter().skip(3).step_by(4);
            all.filter(|a| **a == 255).count()
        };
        assert_eq!((there(0.), there(1.)), (0, 64 * 36));
        assert!(there(0.5) > 0 && there(0.5) < 64 * 36);
    }
}
