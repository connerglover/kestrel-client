//! What the launcher sounds like: the same clicks as the menus in the game, made the same way
//! as in `mod/src/kestrel/Sounds.java`. Without a sound card it stays silent.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, I24, SampleFormat, SizedSample};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const RATE: f64 = 44100.;
/// As loud as the game's menu is from the start.
const LEVEL: f32 = 0.7;
/// Let go of the sound card after this long without a sound.
const IDLE: Duration = Duration::from_secs(8);

/// Plays sounds beside everything else. Opening a sound card can take a while.
pub struct Sounds(Option<Sender<String>>);
impl Sounds {
    pub fn new() -> Self {
        Self(None)
    }
    pub fn play(&mut self, name: String) {
        let sender = self.0.get_or_insert_with(|| {
            let (sender, names) = channel();
            std::thread::spawn(move || work(&names));
            sender
        });
        let _ = sender.send(name);
    }
}

/// A sound that plays, and how far it is.
type Playing = Arc<Mutex<Vec<(Arc<[f32]>, f64)>>>;

fn work(names: &Receiver<String>) {
    let mut made: HashMap<String, Arc<[f32]>> = HashMap::new();
    let playing = Playing::default();
    let mut stream = None;
    loop {
        let name = if stream.is_some() {
            match names.recv_timeout(IDLE) {
                Err(RecvTimeoutError::Timeout) => {
                    stream = None;
                    continue;
                }
                other => other.ok(),
            }
        } else {
            names.recv().ok()
        };
        let Some(name) = name else { return };
        let sound = made
            .entry(name)
            .or_insert_with_key(|name| make(name).into());
        let mut all = playing.lock().unwrap_or_else(PoisonError::into_inner);
        if stream.is_none() {
            all.clear();
        }
        // Someone who sweeps over a list hears no more than this at once.
        if all.len() >= 8 {
            all.remove(0);
        }
        all.push((sound.clone(), 0.));
        drop(all);
        if stream.is_none() {
            stream = open(&playing);
        }
    }
}

fn open(playing: &Playing) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let format = config.sample_format();
    let (config, playing) = (config.config(), playing.clone());
    let stream = match format {
        SampleFormat::F32 => start::<f32>(&device, config, playing),
        SampleFormat::I16 => start::<i16>(&device, config, playing),
        SampleFormat::I24 => start::<I24>(&device, config, playing),
        SampleFormat::I32 => start::<i32>(&device, config, playing),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}
fn start<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    playing: Playing,
) -> Option<cpal::Stream> {
    let (sides, step) = (
        usize::from(config.channels).max(1),
        RATE / f64::from(config.sample_rate),
    );
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut all = playing.lock().unwrap_or_else(PoisonError::into_inner);
        for frame in out.chunks_mut(sides) {
            frame.fill(T::from_sample(mix(&mut all, step)));
        }
    };
    let failed = |e| eprintln!("The launcher's sound stopped. {e}");
    device.build_output_stream(config, fill, failed, None).ok()
}
/// The next moment of everything that plays.
fn mix(all: &mut Vec<(Arc<[f32]>, f64)>, step: f64) -> f32 {
    let mut sum = 0.;
    all.retain_mut(|(sound, at)| {
        let i = *at as usize;
        let Some(next) = sound.get(i + 1) else {
            return false;
        };
        sum += sound[i] + (next - sound[i]) * at.fract() as f32;
        *at += step;
        true
    });
    (sum * LEVEL).tanh()
}

/// One sound as it is, and it again as an echo in a small room.
struct Tape {
    dry: Vec<f64>,
    seed: u32,
}
impl Tape {
    fn new(seconds: f64) -> Self {
        Self {
            dry: vec![0.; (seconds * RATE) as usize],
            seed: 7,
        }
    }
    fn tone(&mut self, f: f64, at: f64, time: f64, loud: f64, up: f64) {
        for (i, out) in self.dry.iter_mut().skip((at * RATE) as usize).enumerate() {
            let t = i as f64 / RATE;
            if t >= time {
                break;
            }
            let fall = || (0.0001 / loud).powf((t - up) / (time - up));
            *out += (t * f * TAU).sin() * loud * if t < up { t / up } else { fall() };
        }
    }
    /// The knock at the start: noise around 2.7 kHz.
    fn knock(&mut self, loud: f64) {
        let w = TAU * 2700. / RATE;
        let alpha = w.sin() / 1.6;
        let (b, a1, a2) = (
            alpha / (1. + alpha),
            -2. * w.cos() / (1. + alpha),
            (1. - alpha) / (1. + alpha),
        );
        let (mut x, mut y) = ([0.; 2], [0.; 2]);
        let count = (0.02 * RATE) as usize;
        for i in 0..count {
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let noise = f64::from(self.seed) / f64::from(u32::MAX) * 2. - 1.;
            let out = b * noise - b * x[1] - a1 * y[0] - a2 * y[1];
            (x, y) = ([noise, x[0]], [out, y[0]]);
            let t = i as f64 / count as f64;
            let part = if t < 0.1 { t / 0.1 } else { (1. - t) / 0.9 };
            self.dry[i] += out * 0.0001 * (loud / 0.0001).powf(part);
        }
    }
    fn wood(&mut self, f: f64, loud: f64) {
        self.tone(f, 0., 0.16, loud, 0.003);
        self.tone(f * 3.93, 0., 0.05, loud * 0.4, 0.003);
        self.knock(loud * 0.5);
    }
    /// Four echoes that feed themselves, softened twice.
    fn done(self) -> Vec<f32> {
        let mut wet = vec![0.; self.dry.len()];
        for length in [1557, 1617, 1491, 1422] {
            let mut line = vec![0.; length];
            for (i, out) in wet.iter_mut().enumerate() {
                let old = line[i % length];
                line[i % length] = self.dry[i] + old * 0.72;
                *out += old * 0.25;
            }
        }
        for length in [225, 556] {
            let mut line = vec![0.; length];
            for (i, out) in wet.iter_mut().enumerate() {
                let old = line[i % length];
                line[i % length] = *out + old * 0.5;
                *out = old - *out * 0.5;
            }
        }
        let both = self.dry.iter().zip(wet);
        both.map(|(dry, wet)| (dry + wet * 0.35) as f32).collect()
    }
}

/// `hover0` to `hover5`, `press`, `back`, `toggle` and `arrive`. Anything else is silent.
fn make(name: &str) -> Vec<f32> {
    let mut t = Tape::new(if name == "arrive" { 1.9 } else { 0.7 });
    match name {
        "press" => {
            t.wood(294., 0.2);
            t.wood(587., 0.1);
        }
        "back" => {
            t.wood(392., 0.13);
            t.tone(294., 0.06, 0.18, 0.12, 0.003);
        }
        "toggle" => t.wood(659., 0.13),
        "arrive" => {
            for (i, f) in [392., 587., 784.].into_iter().enumerate() {
                t.tone(f, i as f64 * 0.07, 1.1, 0.065, 0.01);
            }
        }
        _ => {
            let step = name.strip_prefix("hover").and_then(|n| n.parse().ok());
            let scale = [392., 440., 523., 587., 659., 784.];
            if let Some(f) = step.and_then(|n: usize| scale.get(n)) {
                t.wood(*f, 0.075);
            }
        }
    }
    t.done()
}

#[test]
fn every_sound_is_heard_and_ends_quietly() {
    let loudest = |s: &[f32]| s.iter().fold(0f32, |a, b| a.max(b.abs()));
    for name in ["hover0", "hover5", "press", "back", "toggle", "arrive"] {
        let sound = make(name);
        let (all, end) = (loudest(&sound), loudest(&sound[sound.len() - 400..]));
        assert!((0.05..0.9).contains(&all), "{name} is {all} loud");
        assert!(end < 0.01, "{name} ends at {end}");
        // At another rate it takes as long as it should, and then goes.
        let mut playing = vec![(Arc::from(sound.clone()), 0.)];
        let mut count = 0;
        while !playing.is_empty() {
            mix(&mut playing, RATE / 48000.);
            count += 1;
        }
        let seconds = f64::from(count) / 48000. - sound.len() as f64 / RATE;
        assert!(seconds.abs() < 0.001, "{name}");
    }
    assert_eq!(loudest(&make("nothing")), 0.);
}
