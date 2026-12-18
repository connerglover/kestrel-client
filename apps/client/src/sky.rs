//! Presentation of the latest server readings. No world clock or weather
//! simulation runs here. A fresh time packet always replaces the anchor.
use kestrel_protocol::{time::Time, weather::Weather as Update};
use kestrel_scene::gpu::Daylight;
use std::time::{Duration, Instant};

#[cfg(test)]
mod clock_tests;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub raining: bool,
    pub rain: f32,
    pub thunder: f32,
}

impl Weather {
    pub(crate) fn apply(&mut self, update: Update) {
        match update {
            Update::BeginRain => self.raining = true,
            Update::EndRain => self.raining = false,
            Update::Rain(level) => self.rain = level,
            Update::Thunder(level) => self.thunder = level,
        }
    }
}

#[derive(Default)]
pub(crate) struct Sky {
    pub time: Option<(Time, Instant)>,
    pub weather: Weather,
}

// Negative readings freeze the cycle. Reduce before interpolation to avoid
// overflow or precision loss for very large ages and elapsed times.
fn tick(day: i64, elapsed: Duration) -> u16 {
    let offset = if day < 0 { 0 } else { elapsed.as_millis() / 50 };
    ((u128::from(day.unsigned_abs()) + offset) % 24_000) as u16
}

impl Sky {
    pub fn sample(&self, dimension: i32, now: Instant) -> Option<Daylight> {
        if dimension != 0 {
            return None;
        }
        let (time, received) = self.time?;
        let phase = tick(time.day, now.saturating_duration_since(received));
        // Kestrel's own palette. Keep the night legible, warm the horizon
        // briefly and attenuate the sky independently of local block light.
        let height = (f32::from(phase) * (std::f32::consts::TAU / 24_000.)).sin();
        let mix = (0.5 + 1.5 * height).clamp(0., 1.);
        let sun = mix * mix * (3. - 2. * mix);
        let twilight = 4. * sun * (1. - sun);
        // Strength packets describe the fade even after the rain toggle.
        let storm = self.weather.rain * (0.40 + 0.35 * self.weather.thunder);
        let strength = (0.07 + 0.93 * sun) * (1. - storm);
        let clear = [
            0.006 + 0.26 * sun + 0.25 * twilight,
            0.012 + 0.52 * sun,
            0.036 + 0.86 * sun,
        ];
        let color = clear.map(|c| c * (1. - storm) + 0.19 * strength * storm);
        Some(Daylight { strength, color })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_needs_an_overworld_reading_and_uses_the_completion_time() {
        let now = Instant::now();
        let mut sky = Sky::default();
        assert_eq!(sky.sample(0, now), None);
        let noon = Time { age: -1, day: 6000 };
        sky.time = Some((noon, now));
        assert_eq!(sky.sample(-1, now), None);
        assert_eq!(sky.sample(1, now), None);
        let later = now + Duration::from_secs(600);
        let day = sky.sample(0, now).unwrap();
        let night = sky.sample(0, later).unwrap();
        assert!(day.strength > night.strength);
        sky.time = Some((noon, later));
        assert_eq!(sky.sample(0, later), Some(day));
        assert_eq!(sky.sample(0, now), Some(day));
        sky.time = Some((
            Time {
                day: -18_000,
                ..noon
            },
            now,
        ));
        assert_eq!(sky.sample(0, later), Some(night));
    }

    #[test]
    fn a_whole_cycle_stays_in_range_under_clear_and_stormy_skies() {
        let now = Instant::now();
        let mut sky = Sky::default();
        for day in 0..24_000 {
            sky.time = Some((Time { day, age: i64::MAX }, now));
            let mut last = 2.;
            for (rain, thunder) in [(0., 0.), (1., 0.), (1., 1.)] {
                sky.weather = Weather {
                    rain,
                    thunder,
                    raining: false,
                };
                let frame = sky.sample(0, now).unwrap();
                assert!(frame.strength < last && (0.0..=1.).contains(&frame.strength));
                assert!(frame.color.into_iter().all(|v| (0.0..=1.).contains(&v)));
                last = frame.strength;
            }
        }
    }
}
