//! The clicks, made from tones and noise.

use super::wave::loudness;
use super::Sound;
use crate::program::Level;
use brick_audio::SAMPLE_RATE;
use std::f32::consts::TAU;

/// All sounds get this loudness, see `loudness`; none has a higher peak.
const LEVEL: f32 = 0.1;
const PEAK: f32 = 0.65;

/// A tone that fades: pitch, strength, seconds until it is almost gone (a thousandth).
type Tone = (f32, f32, f32);

struct Maker {
    out: Vec<f32>,
    seed: u32,
}

impl Maker {
    fn new(secs: f32) -> Self {
        Self { out: vec![0.0; (secs * SAMPLE_RATE as f32) as usize], seed: 0x1234_5678 }
    }

    fn add(mut self, f: impl Fn(f32) -> f32) -> Self {
        for (i, o) in self.out.iter_mut().enumerate() {
            *o += f(i as f32 / SAMPLE_RATE as f32);
        }
        self
    }

    /// Things that are hit ring in several tones at once.
    fn tones(self, tones: &[Tone]) -> Self {
        self.add(|t| tones.iter().map(|&(hz, a, secs)| a * (TAU * hz * t).sin() * fade(t, secs)).sum())
    }

    /// Noise around `hz`; a large `wide` lets more of it through. `shape` is its loudness over time.
    fn noise(mut self, hz: f32, wide: f32, shape: impl Fn(f32) -> f32) -> Self {
        let f = 2.0 * (TAU * 0.5 * hz / SAMPLE_RATE as f32).sin();
        let (mut low, mut band) = (0.0f32, 0.0f32);
        for (i, o) in self.out.iter_mut().enumerate() {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let hiss = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low += f * band;
            band += f * (hiss * shape(i as f32 / SAMPLE_RATE as f32) - low - wide * band);
            *o += band * wide;
        }
        self
    }

    /// Same loudness for all, and silent at the end.
    fn done(mut self) -> Vec<f32> {
        let peak = self.out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
        let gain = (LEVEL / loudness(&self.out, 0.05)).min(PEAK / peak);
        let n = self.out.len();
        for (i, s) in self.out.iter_mut().enumerate() {
            *s *= gain * ((n - i) as f32 / 480.0).min(1.0);
        }
        self.out
    }
}

/// From 1 to a thousandth in `secs`.
fn fade(t: f32, secs: f32) -> f32 {
    (-6.9 * t / secs).exp()
}

pub fn make(sound: Sound, level: Level) -> Vec<f32> {
    let up = level == Level::Accent;
    let soft = level == Level::Soft;
    let or = |accent: f32, normal: f32| if up { accent } else { normal };
    // a soft hit has less of the hard, high part
    let hard = if soft { 0.4 } else { 1.0 };
    match sound {
        // two short ticks close together, as from the escapement of a clockwork
        Sound::Click => {
            let hz = or(2700.0, 1900.0);
            let tick = move |t: f32| {
                let ring = |hz: f32, secs: f32| (TAU * hz * t).sin() * fade(t, secs);
                if t < 0.0 { 0.0 } else { ring(hz, 0.055) + 0.35 * ring(hz * 1.83, 0.025) }
            };
            Maker::new(0.08).noise(4500.0, 1.2, |t| 1.1 * hard * fade(t, 0.008)).add(|t| tick(t) + 0.45 * tick(t - 0.011)).done()
        }
        // the hollow under the slit sounds longest, the wood itself is short
        Sound::Wood => {
            let hz = or(1180.0, 820.0);
            Maker::new(0.2)
                .noise(hz * 2.2, 0.8, |t| 1.2 * hard * fade(t, 0.012))
                .tones(&[(hz, 1.0, 0.13), (hz * 1.47, 0.45, 0.07), (hz * 2.71, 0.35 * hard, 0.035), (hz * 4.2, 0.2 * hard, 0.015)])
                .done()
        }
        // even, then off: clearly not something that is hit
        Sound::Beep => {
            let hz = or(1568.0, 1046.5);
            let gate = |t: f32| (t / 0.002).min(1.0) * ((0.075 - t) / 0.012).clamp(0.0, 1.0);
            let wave = |t: f32| (TAU * hz * t).sin() + 0.25 * (TAU * 2.0 * hz * t).sin() + 0.12 * (TAU * 3.0 * hz * t).sin();
            Maker::new(0.08).add(|t| gate(t) * wave(t)).done()
        }
        // two hard sticks: almost one tone, high and ringing
        Sound::Claves => {
            let hz = or(2960.0, 2490.0);
            Maker::new(0.22)
                .noise(hz * 1.6, 1.0, |t| 0.8 * hard * fade(t, 0.004))
                .tones(&[(hz, 1.0, 0.19), (hz * 1.012, 0.25, 0.12), (hz * 2.72, 0.25 * hard, 0.03)])
                .done()
        }
        Sound::Rim => {
            let hz = or(1.18, 1.0);
            Maker::new(0.12)
                .noise(3200.0, 0.9, |t| 1.8 * hard * fade(t, 0.05))
                .tones(&[(430.0 * hz, 0.3, 0.07), (1030.0 * hz, 0.5, 0.07), (1720.0 * hz, 0.8, 0.07), (2650.0 * hz, 0.4 * hard, 0.05)])
                .done()
        }
        // seeds that fall on the wall one after the other; the accent is longer
        Sound::Shaker => {
            let long = or(0.13, 0.07);
            Maker::new(0.16).noise(or(3600.0, 4400.0), 0.6, |t| (t / 0.004).min(1.0) * fade(t, long)).done()
        }
        // The loaded head sounds in whole overtones. Dhin: open, with the low side under it. Nam: the finger
        // rests on the edge, so the lowest tone is missing. Ta: closed and dry.
        Sound::Mridangam => {
            let hz = 311.0;
            let head = |a: [f32; 5], secs: f32| -> [Tone; 5] {
                std::array::from_fn(|i| (hz * (i as f32 + 1.0) * [1.0, 1.0, 1.003, 0.997, 1.006][i], a[i], secs / (1.0 + 0.25 * i as f32)))
            };
            match level {
                Level::Accent => Maker::new(0.5)
                    .noise(2600.0, 1.0, |t| 1.6 * fade(t, 0.012))
                    // the low head gives way a little under the hand, so its tone falls
                    .add(|t| 0.35 * (TAU * (92.0 * t - 0.9 * fade(t, 0.12))).sin() * fade(t, 0.3))
                    .tones(&head([0.35, 0.8, 0.9, 0.7, 0.6], 0.6))
                    .done(),
                Level::Normal => Maker::new(0.35)
                    .noise(3000.0, 1.0, |t| 1.8 * fade(t, 0.012))
                    .tones(&head([0.05, 0.7, 1.0, 0.9, 0.7], 0.36))
                    .done(),
                Level::Soft => Maker::new(0.1)
                    .noise(1900.0, 0.8, |t| 1.6 * fade(t, 0.04))
                    .tones(&head([0.1, 0.5, 0.6, 0.6, 0.5], 0.08))
                    .done(),
            }
        }
        Sound::Count | Sound::Konnakol => Vec::new(),
    }
}
