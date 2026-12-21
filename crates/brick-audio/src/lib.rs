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

/// Metronome sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ClickSound {
    /// Short bright tick.
    #[default]
    Click,
    /// Woodblock-like knock.
    Wood,
    /// Soft electronic beep.
    Beep,
}

/// How strong a click is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickLevel {
    /// First beat of the bar.
    Accent,
    Beat,
    /// Between beats.
    Sub,
}

/// A metronome click in a sequence, in samples from the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClickEvent {
    pub start: u64,
    pub level: ClickLevel,
}

#[derive(Clone, Copy, Debug)]
struct ActiveClick {
    start: u64,
    level: ClickLevel,
}

impl ActiveClick {
    /// Length of a click sound.
    const LEN: u64 = SAMPLE_RATE as u64 / 12;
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
    clicks: Vec<ClickEvent>,
    click_next: usize,
    active_clicks: Vec<ActiveClick>,
    /// Metronome sound and volume (0..1).
    pub click_sound: ClickSound,
    pub click_volume: f32,
    noise: u32,
}

impl Default for Synth {
    fn default() -> Self {
        Self::new()
    }
}

impl Synth {
    pub fn new() -> Self {
        Self {
            clock: 0,
            seq: Vec::new(),
            seq_next: 0,
            seq_origin: None,
            active: Vec::new(),
            gain: 0.18,
            clicks: Vec::new(),
            click_next: 0,
            active_clicks: Vec::new(),
            click_sound: ClickSound::Click,
            click_volume: 0.7,
            noise: 0x1234_5678,
        }
    }

    /// Start notes and metronome clicks together, replacing anything playing.
    pub fn play_with_clicks(&mut self, events: Vec<NoteEvent>, mut clicks: Vec<ClickEvent>) {
        clicks.sort_by_key(|c| c.start);
        self.play(events);
        self.clicks = clicks;
    }

    /// One sample of click `c`, `t` samples after it started.
    fn click_sample(&mut self, c: ActiveClick, t: u64) -> f32 {
        let secs = t as f32 / SAMPLE_RATE as f32;
        let level = match c.level {
            ClickLevel::Accent => 1.0,
            ClickLevel::Beat => 0.7,
            ClickLevel::Sub => 0.35,
        };
        let up = c.level == ClickLevel::Accent;
        let tone = |hz: f32| (TAU as f32 * hz * secs).sin();
        let v = match self.click_sound {
            ClickSound::Click => {
                // noise burst plus a high ping, both very short
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                let n = (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
                let hz = if up { 2600.0 } else { 2000.0 };
                (0.5 * n * (-secs * 900.0).exp()) + tone(hz) * (-secs * 160.0).exp()
            }
            ClickSound::Wood => {
                let hz = if up { 1250.0 } else { 900.0 };
                (tone(hz) + 0.5 * tone(hz * 2.76)) * (-secs * 70.0).exp()
            }
            ClickSound::Beep => {
                let hz = if up { 1320.0 } else { 880.0 };
                let env = if secs < 0.002 { secs / 0.002 } else { (-(secs - 0.002) * 35.0).exp() };
                tone(hz) * env * 0.8
            }
        };
        v * level * self.click_volume * 2.2
    }

    /// Start a sequence now, replacing any playing one.
    pub fn play(&mut self, mut events: Vec<NoteEvent>) {
        events.sort_by_key(|e| e.start);
        self.active.clear();
        self.seq = events;
        self.seq_next = 0;
        self.clicks.clear();
        self.click_next = 0;
        self.active_clicks.clear();
        self.seq_origin = Some(self.clock);
    }

    pub fn stop(&mut self) {
        self.seq.clear();
        self.seq_next = 0;
        self.seq_origin = None;
        self.clicks.clear();
        self.click_next = 0;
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
                while let Some(c) = self.clicks.get(self.click_next) {
                    if origin + c.start > self.clock {
                        break;
                    }
                    self.active_clicks.push(ActiveClick { start: self.clock, level: c.level });
                    self.click_next += 1;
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
            let mut click = 0.0;
            for i in 0..self.active_clicks.len() {
                let c = self.active_clicks[i];
                click += self.click_sample(c, self.clock - c.start);
            }
            l += click;
            r += click;
            frame[0] = (l * self.gain).clamp(-1.0, 1.0);
            frame[1] = (r * self.gain).clamp(-1.0, 1.0);

            self.clock += 1;
            let now = self.clock;
            self.active.retain(|a| !a.done(now));
            self.active_clicks.retain(|c| now < c.start + ActiveClick::LEN);
            let clicks_done = self.click_next >= self.clicks.len() && self.active_clicks.is_empty();
            if self.seq_origin.is_some() && self.seq_next >= self.seq.len() && self.active.is_empty() && clicks_done {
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
    fn clicks_sound_and_end() {
        for sound in [ClickSound::Click, ClickSound::Wood, ClickSound::Beep] {
            let mut s = Synth::new();
            s.click_sound = sound;
            s.play_with_clicks(Vec::new(), vec![ClickEvent { start: 0, level: ClickLevel::Accent }]);
            let mut buf = vec![0.0f32; 2 * 400];
            s.render(&mut buf);
            assert!(buf.iter().any(|x| x.abs() > 0.02), "{sound:?} sounds");
            let mut buf = vec![0.0f32; 2 * SAMPLE_RATE as usize / 4];
            s.render(&mut buf);
            assert!(!s.is_playing(), "{sound:?} ends");
        }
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
