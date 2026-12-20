//! Tiny additive synth and note sequencer. Pure Rust, no platform code: a runner calls
//! `Synth::render` from its audio callback. Placeholder sound until we add a SoundFont
//! (rustysynth); the public API should survive that swap.

use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};

pub const SAMPLE_RATE: u32 = 48_000;

pub type SharedSynth = Arc<Mutex<Synth>>;

pub fn shared() -> SharedSynth {
    Arc::new(Mutex::new(Synth::new()))
}

/// A note in a sequence. Times are in samples from the start of the sequence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub start: u64,
    pub len: u64,
    pub midi: u8,
    pub velocity: f32,
    /// -1.0 (left) .. 1.0 (right)
    pub pan: f32,
}

#[derive(Clone, Copy, Debug)]
struct Active {
    start: u64, // absolute sample
    len: u64,
    phase: f64,
    inc: f64,
    velocity: f32,
    pan: f32,
}

const ATTACK: u64 = SAMPLE_RATE as u64 / 100; // 10 ms
const RELEASE: u64 = SAMPLE_RATE as u64 / 12; // ~80 ms

impl Active {
    fn env(&self, t: u64) -> f32 {
        if t < ATTACK {
            t as f32 / ATTACK as f32
        } else if t < self.len {
            // gentle decay towards 0.7 sustain
            let d = (t - ATTACK) as f32 / SAMPLE_RATE as f32;
            0.7 + 0.3 * (-d * 3.0).exp()
        } else {
            let r = (t - self.len) as f32 / RELEASE as f32;
            (1.0 - r).max(0.0) * 0.7
        }
    }

    fn done(&self, now: u64) -> bool {
        now >= self.start + self.len + RELEASE
    }
}

pub fn midi_to_hz(midi: u8) -> f64 {
    440.0 * 2f64.powf((midi as f64 - 69.0) / 12.0)
}

pub struct Synth {
    /// Absolute sample clock; always runs while audio is open.
    clock: u64,
    seq: Vec<NoteEvent>,
    seq_next: usize,
    seq_origin: Option<u64>,
    active: Vec<Active>,
    pub gain: f32,
}

impl Default for Synth {
    fn default() -> Self {
        Self::new()
    }
}

impl Synth {
    pub fn new() -> Self {
        Self { clock: 0, seq: Vec::new(), seq_next: 0, seq_origin: None, active: Vec::new(), gain: 0.18 }
    }

    /// Start a sequence now, replacing any playing one.
    pub fn play(&mut self, mut events: Vec<NoteEvent>) {
        events.sort_by_key(|e| e.start);
        self.active.clear();
        self.seq = events;
        self.seq_next = 0;
        self.seq_origin = Some(self.clock);
    }

    pub fn stop(&mut self) {
        self.seq.clear();
        self.seq_next = 0;
        self.seq_origin = None;
        for a in &mut self.active {
            // release now
            let t = self.clock.saturating_sub(a.start);
            a.len = a.len.min(t);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.seq_origin.is_some()
    }

    /// Samples since the current sequence started.
    pub fn position(&self) -> Option<u64> {
        self.seq_origin.map(|o| self.clock - o)
    }

    /// Play one note right away (editing feedback), without touching the sequence.
    pub fn preview(&mut self, midi: u8, ms: u32) {
        let len = SAMPLE_RATE as u64 * ms as u64 / 1000;
        self.start_note(self.clock, len, midi, 0.8, 0.0);
    }

    fn start_note(&mut self, start: u64, len: u64, midi: u8, velocity: f32, pan: f32) {
        if self.active.len() >= 24 {
            self.active.remove(0);
        }
        let inc = TAU * midi_to_hz(midi) / SAMPLE_RATE as f64;
        self.active.push(Active { start, len, phase: 0.0, inc, velocity, pan });
    }

    /// Fill interleaved stereo f32 samples.
    pub fn render(&mut self, out: &mut [f32]) {
        for frame in out.chunks_exact_mut(2) {
            if let Some(origin) = self.seq_origin {
                while let Some(e) = self.seq.get(self.seq_next) {
                    if origin + e.start > self.clock {
                        break;
                    }
                    let e = *e;
                    self.start_note(self.clock, e.len, e.midi, e.velocity, e.pan);
                    self.seq_next += 1;
                }
            }

            let (mut l, mut r) = (0.0f32, 0.0f32);
            for a in &mut self.active {
                let t = self.clock.saturating_sub(a.start);
                let p = a.phase;
                // soft organ-like tone
                let s = (p.sin() + 0.35 * (2.0 * p).sin() + 0.12 * (3.0 * p).sin()) as f32;
                let v = s * a.env(t) * a.velocity;
                l += v * (1.0 - a.pan) * 0.5;
                r += v * (1.0 + a.pan) * 0.5;
                a.phase = (p + a.inc) % TAU;
            }
            frame[0] = (l * self.gain).clamp(-1.0, 1.0);
            frame[1] = (r * self.gain).clamp(-1.0, 1.0);

            self.clock += 1;
            let now = self.clock;
            self.active.retain(|a| !a.done(now));
            if self.seq_origin.is_some() && self.seq_next >= self.seq.len() && self.active.is_empty() {
                self.seq_origin = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a4_is_440() {
        assert!((midi_to_hz(69) - 440.0).abs() < 1e-9);
    }

    #[test]
    fn sequence_plays_and_ends() {
        let mut s = Synth::new();
        s.play(vec![NoteEvent { start: 100, len: 1000, midi: 60, velocity: 1.0, pan: 0.0 }]);
        let mut buf = vec![0.0f32; 2 * 50];
        s.render(&mut buf);
        assert!(buf.iter().all(|x| *x == 0.0), "silent before note start");
        let mut buf = vec![0.0f32; 2 * 2000];
        s.render(&mut buf);
        assert!(buf.iter().any(|x| x.abs() > 0.01), "note sounds");
        let mut buf = vec![0.0f32; 2 * SAMPLE_RATE as usize];
        s.render(&mut buf);
        assert!(!s.is_playing(), "sequence finished");
    }
}
