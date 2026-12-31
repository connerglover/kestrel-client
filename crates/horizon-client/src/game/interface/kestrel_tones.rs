//! What Sparrow's menus sound like, as `Sounds.java` makes it for 1.8.9. Every sound is made
//! here, so nothing of the game's is used.
use super::Game;
use horizon_core::random::{LegacyRandom, RandomSource as _};
use std::{
    cell::RefCell,
    collections::HashMap,
    f64::consts::PI,
    sync::{Arc, Mutex, Once},
    time::Instant,
};

const RATE: u32 = 44_100;
/// Length of what a place sounds like, before it repeats.
const BED: f64 = 14.;
const ALL: [&str; 20] = [
    "hover0", "hover1", "hover2", "hover3", "hover4", "hover5", "press", "back", "toggle", "fly",
    "call", "glide", "dive", "rise", "arrive", "flies", "rain", "snow", "dust", "cave",
];

static MADE: Mutex<Option<HashMap<&'static str, Arc<Vec<f32>>>>> = Mutex::new(None);

struct State {
    loud: f32,
    /// What the place on show sounds like, and what plays of it.
    place: &'static str,
    bed: Option<(&'static str, u64)>,
    old: Option<(u64, Instant)>,
}
thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State { loud: 0.7, place: "", bed: None, old: None })
    };
}

/// How loud they are, and 0 for none.
pub(super) fn set(loud: f32) {
    STATE.with_borrow_mut(|s| s.loud = loud.clamp(0., 1.));
}
pub(super) fn place(kind: &'static str) {
    STATE.with_borrow_mut(|s| s.place = kind);
}
/// The game stopped every sound.
pub(super) fn forget() {
    STATE.with_borrow_mut(|s| (s.bed, s.old) = (None, None));
}

fn made(name: &str) -> Option<Arc<Vec<f32>>> {
    static START: Once = Once::new();
    START.call_once(|| {
        // Made beside the game. Until one is ready, it is silent.
        let work = || {
            for name in ALL.into_iter().chain(["embers"]) {
                let sound = Arc::new(make(name));
                let mut all = MADE.lock().unwrap_or_else(|e| e.into_inner());
                all.get_or_insert_default().insert(name, sound);
            }
        };
        let _ = std::thread::Builder::new().name("kestrel-sounds".into()).spawn(work);
    });
    let all = MADE.lock().unwrap_or_else(|e| e.into_inner());
    all.as_ref()?.get(name).cloned()
}

impl Game<'_> {
    pub(super) fn kestrel_tone(&mut self, name: &str) {
        let loud = STATE.with_borrow(|s| s.loud);
        let Some(sound) = made(name).filter(|_| loud > 0.) else {
            return;
        };
        let how = mod_api::SoundPlay::ui(&format!("kestrel:{name}")).with_volume(loud);
        self.audio.play_mod_pcm(&how, sound, RATE, 1, 0, 0);
    }
    /// With every frame: fade from one place's sound to another's.
    pub(super) fn kestrel_bed(&mut self) {
        let (loud, want, bed, old) = STATE.with_borrow(|s| (s.loud, s.place, s.bed, s.old));
        if let Some((id, since)) = old
            && since.elapsed().as_secs_f32() > 1.5
        {
            self.audio.stop_mod_sound(id);
            STATE.with_borrow_mut(|s| s.old = None);
        }
        let want = if loud > 0. { want } else { "" };
        if bed.map_or("", |b| b.0) == want || old.is_some() {
            return;
        }
        let sound = made(want);
        if !want.is_empty() && sound.is_none() {
            return;
        }
        if let Some((_, id)) = bed {
            self.audio.fade_mod_sound(id, 0., 18);
            STATE.with_borrow_mut(|s| s.old = Some((id, Instant::now())));
        }
        let new = sound.map(|sound| {
            let how = mod_api::SoundPlay::ui(&format!("kestrel:{want}"));
            let how = how.with_volume(0.).looping(0);
            let id = self.audio.play_mod_pcm(&how, sound, RATE, 1, 0, 0);
            self.audio.fade_mod_sound(id, loud, 32);
            (want, id)
        });
        STATE.with_borrow_mut(|s| s.bed = new);
    }
}

/// One sound as it is, and the part of it that echoes in a small room.
struct Tape {
    dry: Vec<f64>,
    wet: Vec<f64>,
    random: LegacyRandom,
}
#[derive(Default)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}
impl Filter {
    fn band(&mut self, f: f64, q: f64) {
        let w = 2. * PI * f / f64::from(RATE);
        let alpha = w.sin() / (2. * q);
        self.set([alpha, 0., -alpha], w.cos(), alpha);
    }
    fn low(&mut self, f: f64) {
        let w = 2. * PI * f / f64::from(RATE);
        let c = w.cos();
        self.set([(1. - c) / 2., 1. - c, (1. - c) / 2.], c, w.sin() / 2.);
    }
    fn set(&mut self, b: [f64; 3], cos: f64, alpha: f64) {
        let a0 = 1. + alpha;
        self.b = b.map(|b| b / a0);
        self.a = [-2. * cos / a0, (1. - alpha) / a0];
    }
    fn next(&mut self, x: f64) -> f64 {
        let ([b0, b1, b2], [a1, a2]) = (self.b, self.a);
        let y = b0 * x + b1 * self.x[0] + b2 * self.x[1] - a1 * self.y[0] - a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}
impl Tape {
    fn new(seconds: f64) -> Self {
        let long = (seconds * f64::from(RATE)) as usize;
        Self {
            dry: vec![0.; long],
            wet: vec![0.; long],
            random: LegacyRandom::new(7),
        }
    }
    fn noise(&mut self) -> f64 {
        self.random.next_double() * 2. - 1.
    }
    /// A tone from one height to another that swells for `up` seconds and fades.
    fn glide(&mut self, f: [f64; 2], at: f64, time: f64, loud: f64, up: f64, soft: bool) {
        let rate = f64::from(RATE);
        let first = (at * rate) as usize;
        let mut turn = 0_f64;
        for i in 0..(time * rate) as usize {
            if first + i >= self.dry.len() {
                break;
            }
            let t = i as f64 / rate;
            turn += f[0] * (f[1] / f[0]).powf(t / time) / rate;
            let wave = if soft {
                (turn * 2. * PI).sin()
            } else {
                4. * (turn - (turn + 0.5).floor()).abs() - 1.
            };
            let gain = if t < up {
                loud * t / up
            } else {
                loud * (0.0001 / loud).powf((t - up) / (time - up))
            };
            self.dry[first + i] += wave * gain;
            self.wet[first + i] += wave * gain;
        }
    }
    fn tone(&mut self, f: f64, at: f64, time: f64, loud: f64) {
        self.glide([f, f], at, time, loud, 0.003, true);
    }
    /// Wind: noise through a filter that moves.
    fn air(&mut self, at: f64, time: f64, loud: f64, [from, to]: [f64; 2], q: f64, peak: f64) {
        let first = (at * f64::from(RATE)) as usize;
        let count = (time * f64::from(RATE)) as usize;
        let mut filter = Filter::default();
        for i in 0..count {
            if first + i >= self.dry.len() {
                break;
            }
            let t = i as f64 / count as f64;
            let rises = t < peak;
            let part = if rises { t / peak } else { (t - peak) / (1. - peak) };
            if i % 64 == 0 {
                let f = if rises {
                    from * (to / from).powf(part)
                } else {
                    to * (from * 0.8 / to).powf(part)
                };
                filter.band(f, q);
            }
            let gain = 0.0001 * (loud / 0.0001).powf(if rises { part } else { 1. - part });
            let noise = self.noise();
            self.dry[first + i] += filter.next(noise) * gain;
        }
    }
    fn wood(&mut self, f: f64, loud: f64) {
        self.tone(f, 0., 0.16, loud);
        self.tone(f * 3.93, 0., 0.05, loud * 0.4);
        self.air(0., 0.02, loud * 0.5, [2500., 3000.], 0.8, 0.1);
    }
    /// Wind that swells and fades by itself. `speed` in whole turns keeps the end next to the
    /// start.
    fn wind(&mut self, low: bool, f: f64, loud: f64, sway: f64, speed: f64) {
        let mut filter = Filter::default();
        if low {
            filter.low(f);
        } else {
            filter.band(f, 1.);
        }
        let (long, fade) = (self.dry.len(), RATE as usize);
        let raw: Vec<f64> = (0..long + fade)
            .map(|_| {
                let noise = self.noise();
                filter.next(noise)
            })
            .collect();
        for i in 0..long {
            let mut one = raw[i];
            if i < fade {
                let part = i as f64 / fade as f64;
                one = one * part.sqrt() + raw[long + i] * (1. - part).sqrt();
            }
            let turn = (2. * PI * speed * i as f64 / long as f64).sin();
            self.dry[i] += one * loud * (1. + sway * turn);
        }
    }
    /// Four echoes that feed themselves, softened twice.
    fn done(self) -> Vec<f32> {
        let mut out = vec![0.; self.wet.len()];
        for long in [1557, 1617, 1491, 1422] {
            let mut line = vec![0.; long];
            for (i, o) in out.iter_mut().enumerate() {
                let old = line[i % long];
                line[i % long] = self.wet[i] + old * 0.72;
                *o += old * 0.25;
            }
        }
        for long in [225, 556] {
            let mut line = vec![0.; long];
            for (i, o) in out.iter_mut().enumerate() {
                let (old, new) = (line[i % long], *o);
                line[i % long] = new + old * 0.5;
                *o = old - new * 0.5;
            }
        }
        let all = out.into_iter().zip(self.dry);
        all.map(|(echo, dry)| (echo * 0.35 + dry).tanh() as f32).collect()
    }
    fn bed(&mut self, kind: &str) {
        match kind {
            "snow" => {
                self.wind(false, 480., 0.07, 0.7, 1.);
                self.wind(false, 1500., 0.012, 0.9, 2.);
            }
            "dust" => {
                self.wind(false, 620., 0.09, 0.8, 2.);
                self.wind(true, 200., 0.1, 0.5, 1.);
            }
            "embers" => {
                self.wind(true, 130., 0.3, 0.4, 3.);
                self.wind(true, 420., 0.03, 0.5, 5.);
            }
            "cave" => {
                self.wind(true, 110., 0.22, 0.5, 1.);
                self.wind(false, 300., 0.02, 0.8, 2.);
            }
            // The game itself adds the rain.
            _ => {
                self.wind(true, 420., 0.05, 0.6, 1.);
                self.wind(false, 900., 0.018, 0.8, 3.);
            }
        }
        // Animals, sparks and drops, now and then. The last ones end before the start comes
        // again.
        let mut at = 0.8;
        while at < BED - 1.8 {
            let r = self.random.next_double();
            if self.random.next_double() >= 0.35 {
                match kind {
                    "flies" if r < 0.7 => {
                        for i in 0..6 {
                            let f = 4300. + r * 500.;
                            self.glide([f; 2], at + f64::from(i) * 0.055, 0.035, 0.008, 0.008, true);
                        }
                    }
                    "flies" => {
                        self.glide([1800., 2500.], at, 0.13, 0.016, 0.003, true);
                        self.glide([2300., 1900.], at + 0.17, 0.16, 0.014, 0.003, true);
                    }
                    "embers" if r < 0.5 => {
                        self.glide([900. + r * 900., 1700.], at, 0.09, 0.04, 0.003, true);
                    }
                    "embers" => self.glide([120. + r * 60., 60.], at, 0.16, 0.13, 0.003, true),
                    "snow" if r < 0.4 => {
                        for (i, f) in [1568., 2093., 2349.].into_iter().enumerate() {
                            self.tone(f, at + i as f64 * 0.16, 1.4, 0.009);
                        }
                    }
                    "cave" if r < 0.6 => {
                        self.glide([1250. + r * 500., 1900.], at, 0.12, 0.02, 0.003, true);
                    }
                    _ => {}
                }
            }
            at += 1.5;
        }
    }
}

fn make(name: &str) -> Vec<f32> {
    let mut t = Tape::new(match name {
        "press" | "back" => 0.7,
        "fly" => 2.8,
        "call" => 1.2,
        "glide" => 0.8,
        "dive" => 3.8,
        "rise" => 1.8,
        "arrive" => 1.9,
        "flies" | "rain" | "snow" | "dust" | "cave" | "embers" => BED,
        _ => 0.6,
    });
    match name {
        "press" => {
            t.wood(294., 0.2);
            t.wood(587., 0.1);
        }
        "back" => {
            t.wood(392., 0.13);
            t.tone(294., 0.06, 0.18, 0.12);
        }
        "toggle" => t.wood(659., 0.13),
        "fly" => {
            t.air(0., 2.8, 0.5, [180., 950.], 0.8, 0.45);
            t.air(0., 2.5, 0.16, [900., 3200.], 1.4, 0.5);
            for i in 0..7 {
                let i = f64::from(i);
                t.air(0.05 + i * 0.1, 0.09, 0.22 - i * 0.024, [300., 620.], 0.8, 0.3);
            }
        }
        "call" => {
            for i in 0..5 {
                let f = 2350. + t.random.next_double() * 90.;
                t.glide([f, 2900.], f64::from(i) * 0.115, 0.085, 0.05, 0.012, false);
            }
        }
        "glide" => t.air(0., 0.8, 0.14, [250., 700.], 0.8, 0.4),
        "dive" => {
            t.air(0., 1.9, 0.75, [120., 1500.], 0.8, 0.8);
            t.glide([70., 38.], 1.35, 0.8, 0.5, 0.06, true);
            for (i, f) in [196., 294., 392., 587.].into_iter().enumerate() {
                t.glide([f; 2], 1.45 + i as f64 * 0.03, 1.8, 0.08, 0.03, true);
            }
        }
        "rise" => {
            t.air(0., 1.6, 0.5, [1000., 1500.], 0.8, 0.15);
            t.glide([46., 84.], 0., 0.7, 0.35, 0.05, true);
        }
        "arrive" => {
            for (i, f) in [392., 587., 784.].into_iter().enumerate() {
                t.glide([f; 2], i as f64 * 0.07, 1.1, 0.065, 0.01, true);
            }
        }
        _ => match name.strip_prefix("hover").and_then(|n| n.parse::<usize>().ok()) {
            Some(n) => t.wood([392., 440., 523., 587., 659., 784.][n % 6], 0.075),
            None => t.bed(name),
        },
    }
    t.done()
}

#[cfg(test)]
mod tests {
    #[test]
    fn sounds_are_heard_and_never_too_loud() {
        for name in super::ALL {
            let all = super::make(name);
            let most = all.iter().fold(0_f32, |m, n| m.max(n.abs()));
            assert!(most > 0.005 && most < 1. && all.iter().all(|n| n.is_finite()), "{name}");
        }
    }
}
