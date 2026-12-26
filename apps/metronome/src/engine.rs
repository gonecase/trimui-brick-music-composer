//! Plays a `Program`, sample by sample. No device code, so tests can listen to it.

use crate::drone::Drone;
use crate::program::{Hit, Program};
use crate::sounds::Bank;
use brick_audio::{Source, SAMPLE_RATE};
use std::sync::{Arc, Mutex};

pub type SharedEngine = Arc<Mutex<Engine>>;

/// Tempo in beats per minute.
pub const BPM: std::ops::RangeInclusive<f64> = 20.0..=300.0;
/// Speeds of segments cannot go beyond these.
const FASTEST: f64 = 600.0;
const VOICES: usize = 32;
/// A word that is cut off fades in this many samples.
const FADE: u32 = 240;

struct Voice {
    data: Arc<[f32]>,
    pos: usize,
    gain: f32,
    /// Layer of a spoken word.
    says: Option<u8>,
    /// Samples left of a fade, and its length.
    fade: Option<(u32, u32)>,
}

/// Where the engine is, for the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub playing: bool,
    /// Segment of the program, and beats since its start.
    pub segment: usize,
    pub at: f64,
    /// Times that the end of the program was reached.
    pub rounds: u32,
    /// Beats since Start, through all segments.
    pub total: f64,
    /// Tempo right now, with the speed of the segment.
    pub bpm: f64,
    /// Seconds since the last hit; large before the first.
    pub since: f32,
    /// Seconds of playing.
    pub seconds: f32,
    /// Times that another program took over since Start; `rounds` begins again then.
    pub swaps: u32,
    /// Another program takes over at the next beat.
    pub waiting: bool,
}

pub struct Engine {
    pub bank: Bank,
    pub drone: Drone,
    program: Option<Program>,
    /// Takes over at the next beat.
    next: Option<Program>,
    playing: bool,
    segment: usize,
    at: f64,
    /// Next hit of the segment.
    hit: usize,
    rounds: u32,
    swaps: u32,
    total: f64,
    pub bpm: f64,
    /// 1.0 = normal.
    pub volume: f32,
    now_volume: f32,
    voices: Vec<Voice>,
    samples: u64,
    last_hit: Option<u64>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            bank: Bank::new(),
            drone: Drone::new(),
            program: None,
            next: None,
            playing: false,
            segment: 0,
            at: 0.0,
            hit: 0,
            rounds: 0,
            swaps: 0,
            total: 0.0,
            bpm: 60.0,
            volume: 1.0,
            now_volume: 1.0,
            voices: Vec::with_capacity(VOICES),
            samples: 0,
            last_hit: None,
        }
    }

    /// Play `p` from now on. A program of the same shape takes over in the middle, another one starts
    /// from its beginning at the next beat.
    pub fn set(&mut self, p: Program) {
        if p.segments.is_empty() || p.segments.iter().any(|s| s.beats.is_nan() || s.beats < 0.01) {
            return;
        }
        let same = self.program.as_ref().is_some_and(|old| old.same_shape(&p));
        if same {
            // hits before now were played already
            let at = self.at;
            self.hit = p.segments[self.segment].hits.partition_point(|h| h.at < at - 1e-9);
            self.program = Some(p);
            self.next = None;
        } else if self.playing {
            self.next = Some(p);
        } else {
            self.program = Some(p);
            self.rewind();
        }
    }

    fn rewind(&mut self) {
        (self.segment, self.at, self.hit, self.rounds) = (0, 0.0, 0, 0);
    }

    pub fn start(&mut self) {
        if let Some(p) = self.next.take() {
            self.program = Some(p);
        }
        self.rewind();
        (self.total, self.samples, self.last_hit, self.swaps) = (0.0, 0, None, 0);
        self.playing = self.program.is_some();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        for v in &mut self.voices {
            v.fade.get_or_insert((FADE * 4, FADE * 4));
        }
    }

    pub fn status(&self) -> Status {
        let speed = self.program.as_ref().and_then(|p| p.segments.get(self.segment)).map_or(1.0, |s| s.speed);
        let secs = |n: u64| n as f32 / SAMPLE_RATE as f32;
        Status {
            playing: self.playing,
            segment: self.segment,
            at: self.at,
            rounds: self.rounds,
            total: self.total,
            bpm: self.bpm * speed,
            since: self.last_hit.map_or(f32::MAX, |n| secs(self.samples - n)),
            seconds: secs(self.samples),
            swaps: self.swaps,
            waiting: self.next.is_some(),
        }
    }

    /// Hear one sound now.
    pub fn preview(&mut self, h: Hit) {
        self.sound(h);
    }

    fn sound(&mut self, h: Hit) {
        let Some((data, spoken)) = self.bank.get(h.sound, h.level, h.word) else { return };
        let says = spoken.then_some(h.layer);
        if says.is_some() {
            for v in self.voices.iter_mut().filter(|v| v.says == says) {
                v.fade.get_or_insert((FADE, FADE));
            }
        }
        // a soft word must still be understood
        let level = if spoken { h.level.gain().max(0.55) } else { h.level.gain() };
        if self.voices.len() >= VOICES {
            self.voices.remove(0);
        }
        self.voices.push(Voice { data, pos: 0, gain: h.gain * level, says, fade: None });
    }

    /// Play the hits that are due, then move on by one sample.
    fn step(&mut self) {
        while let Some(&h) = self.program.as_ref().and_then(|p| p.segments[self.segment].hits.get(self.hit)) {
            if h.at > self.at + 1e-9 {
                break;
            }
            self.hit += 1;
            self.last_hit = Some(self.samples);
            self.sound(h);
        }
        let Some(p) = &self.program else { return };
        let (beats, speed, count, again) = (p.segments[self.segment].beats, p.segments[self.segment].speed, p.segments.len(), p.again);
        let inc = (self.bpm * speed).clamp(1.0, FASTEST) / 60.0 / SAMPLE_RATE as f64;
        let before = self.at;
        self.at += inc;
        self.total += inc;
        self.samples += 1;
        let ended = self.at >= beats - 1e-9;
        if self.next.is_some() && (ended || (self.at + 1e-9).floor() > (before + 1e-9).floor()) {
            // what plays only once, such as a count-in, does not come again
            let begun = self.segment >= p.once();
            self.program = self.next.take();
            self.rewind();
            self.swaps += 1;
            if let (true, Some(p)) = (begun, &self.program) {
                self.segment = p.once();
            }
        } else if ended {
            self.at = (self.at - beats).max(0.0);
            self.hit = 0;
            self.segment += 1;
            if self.segment >= count {
                self.rounds += 1;
                self.segment = again;
                if again >= count {
                    self.segment = 0;
                    self.stop();
                }
            }
        }
    }
}

/// Leaves normal levels alone and rounds off loud ones.
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    if x.abs() <= KNEE { x } else { x.signum() * (KNEE + (1.0 - KNEE) * ((x.abs() - KNEE) / (1.0 - KNEE)).tanh()) }
}

impl Source for Engine {
    fn render(&mut self, out: &mut [f32]) {
        self.drone.render(out);
        for frame in out.chunks_exact_mut(2) {
            if self.playing {
                self.step();
            }
            self.now_volume += (self.volume - self.now_volume) * 0.004;
            let mut x = 0.0;
            for v in &mut self.voices {
                let mut s = v.data.get(v.pos).copied().unwrap_or(0.0) * v.gain;
                v.pos += 1;
                if let Some((n, of)) = &mut v.fade {
                    s *= *n as f32 / *of as f32;
                    *n = n.saturating_sub(1);
                }
                x += s;
            }
            self.voices.retain(|v| v.pos < v.data.len() && v.fade.is_none_or(|f| f.0 > 0));
            let click = x * self.now_volume;
            frame[0] = soft_clip(click + frame[0]);
            frame[1] = soft_clip(click + frame[1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{Cycle, Level, Segment};
    use crate::sounds::Sound;

    fn clicks(n: usize) -> Program {
        Program::repeat(&Cycle::new(n as f64, (0..n).map(|i| Hit::new(i as f64, Sound::Click, Level::Normal)).collect()))
    }

    /// Times in seconds where sound begins after silence.
    fn starts(e: &mut Engine, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * SAMPLE_RATE as f32) as usize * 2];
        e.render(&mut out);
        let (mut found, mut quiet) = (Vec::new(), 10_000);
        for (i, f) in out.chunks(2).enumerate() {
            if f[0].abs() > 0.02 {
                if quiet > 4000 {
                    found.push(i as f32 / SAMPLE_RATE as f32);
                }
                quiet = 0;
            } else {
                quiet += 1;
            }
        }
        found
    }

    fn near(got: &[f32], want: &[f32]) {
        assert!(got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.002), "{got:?} {want:?}");
    }

    #[test]
    fn keeps_time_and_follows_the_tempo() {
        let mut e = Engine::new();
        e.bpm = 120.0;
        e.set(clicks(1));
        e.start();
        near(&starts(&mut e, 2.0), &[0.0, 0.5, 1.0, 1.5]);
        e.bpm = 60.0;
        near(&starts(&mut e, 2.0), &[0.0, 1.0]);
        // no drift in ten minutes
        e.bpm = 97.0;
        e.start();
        let mut out = vec![0.0; SAMPLE_RATE as usize * 2];
        (0..600).for_each(|_| e.render(&mut out));
        assert!((e.status().total - 970.0).abs() < 1e-4);
    }

    #[test]
    fn half_speed_then_full_and_again() {
        let hits: Arc<[Hit]> = clicks(2).segments[0].hits.clone();
        let seg = |speed| Segment { beats: 2.0, speed, hits: hits.clone() };
        let mut e = Engine::new();
        e.bpm = 120.0;
        e.set(Program { segments: vec![seg(0.5), seg(1.0)], again: 0, bar: None });
        e.start();
        near(&starts(&mut e, 3.9), &[0.0, 1.0, 2.0, 2.5, 3.0]);
        assert_eq!(e.status().rounds, 1);
    }

    #[test]
    fn stops_at_the_end_and_changes_on_a_beat() {
        let mut e = Engine::new();
        e.bpm = 120.0;
        e.set(Program { again: 9, ..clicks(2) });
        e.start();
        near(&starts(&mut e, 2.0), &[0.0, 0.5]);
        assert!(!e.status().playing);
        e.set(clicks(4));
        e.start();
        near(&starts(&mut e, 0.75), &[0.0, 0.5]);
        e.set(clicks(3));
        near(&starts(&mut e, 0.5), &[0.25]);
        assert_eq!(e.status().segment, 0);
        assert!(e.status().at < 1.0);
    }
}
