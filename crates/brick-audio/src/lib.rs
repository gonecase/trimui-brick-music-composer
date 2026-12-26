//! Note sequencer with two sounds: a simple tone and a recorded guitar. Pure Rust, no platform
//! code: a runner calls `Synth::render` from its audio callback.

mod guitar;
pub use guitar::Guitar;

use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};

pub const SAMPLE_RATE: u32 = 48_000;

pub type SharedSynth = Arc<Mutex<Synth>>;

/// Something that makes sound; `Synth` is one, and an app can bring its own.
pub trait Source: Send {
    /// Fill interleaved stereo f32 samples.
    fn render(&mut self, out: &mut [f32]);
}

pub type SharedSource = Arc<Mutex<dyn Source>>;

impl Source for Synth {
    fn render(&mut self, out: &mut [f32]) {
        Synth::render(self, out)
    }
}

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
    /// Which of the synth's `volumes` applies.
    pub channel: usize,
    /// Guitar string (0 = low E) to play it on, if known.
    pub string: Option<u8>,
}

/// What plays the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Instrument {
    #[default]
    Tone,
    /// Recorded guitar; the tone is used while it is not loaded.
    Guitar,
}

#[derive(Clone, Default)]
pub enum GuitarState {
    #[default]
    Missing,
    Loading,
    Ready(Arc<Guitar>),
}

/// Number of channels with their own volume.
pub const CHANNELS: usize = 4;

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
    channel: usize,
    /// Guitar recording; `phase` and `inc` are then the position in it and the step.
    recording: Option<usize>,
    string: u8,
}

/// A stopped string takes this long to go quiet.
const DAMP: u64 = SAMPLE_RATE as u64 / 7;
/// Brings the recordings to the level of the tone.
const GUITAR_GAIN: f32 = 3.6;
/// How much of the room is heard.
const ROOM: f32 = 0.35;

const ATTACK: u64 = SAMPLE_RATE as u64 / 100; // 10 ms
const RELEASE: u64 = SAMPLE_RATE as u64 / 12; // ~80 ms

impl Active {
    fn env(&self, t: u64) -> f32 {
        if self.recording.is_some() {
            let r = t.saturating_sub(self.len) as f32 / DAMP as f32;
            return (1.0 - r).max(0.0).powi(2);
        }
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
        now >= self.start + self.len + if self.recording.is_some() { DAMP } else { RELEASE }
    }
}

pub fn midi_to_hz(midi: u8) -> f64 {
    440.0 * 2f64.powf((midi as f64 - 69.0) / 12.0)
}

/// Leaves normal levels alone and rounds off loud ones, so high volumes do not crackle.
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.7;
    if x.abs() <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((x.abs() - KNEE) / (1.0 - KNEE)).tanh())
    }
}

pub struct Synth {
    /// Absolute sample clock; always runs while audio is open.
    clock: u64,
    seq: Vec<NoteEvent>,
    seq_next: usize,
    seq_origin: Option<u64>,
    active: Vec<Active>,
    pub gain: f32,
    /// Volume of everything, and of each channel (1.0 = normal). Changes are heard at once,
    /// also while playing.
    pub master: f32,
    pub volumes: [f32; CHANNELS],
    /// Volumes in use: they glide to the ones above, to avoid clicks.
    now_master: f32,
    now_volumes: [f32; CHANNELS],
    clicks: Vec<ClickEvent>,
    click_next: usize,
    active_clicks: Vec<ActiveClick>,
    /// Metronome sound and volume (0..1).
    pub click_sound: ClickSound,
    pub click_volume: f32,
    noise: u32,
    pub instrument: Instrument,
    pub guitar: GuitarState,
    room: guitar::Room,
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
            master: 1.0,
            volumes: [1.0; CHANNELS],
            now_master: 1.0,
            now_volumes: [1.0; CHANNELS],
            clicks: Vec::new(),
            click_next: 0,
            active_clicks: Vec::new(),
            click_sound: ClickSound::Click,
            click_volume: 0.7,
            noise: 0x1234_5678,
            instrument: Instrument::Tone,
            guitar: GuitarState::Missing,
            room: guitar::Room::new(),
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
        self.release_all();
    }

    pub fn is_playing(&self) -> bool {
        self.seq_origin.is_some()
    }

    /// Samples since the current sequence started.
    pub fn position(&self) -> Option<u64> {
        self.seq_origin.map(|o| self.clock - o)
    }

    /// Play one note right away (editing feedback), without touching the sequence.
    pub fn preview(&mut self, midi: u8, ms: u32, channel: usize, string: Option<u8>) {
        let mut len = SAMPLE_RATE as u64 * ms as u64 / 1000;
        if self.playing_guitar().is_some() {
            // let it ring, but only until the next one
            len *= 3;
            self.release_all();
        }
        self.start_note(self.clock, NoteEvent { start: 0, len, midi, velocity: 0.8, pan: 0.0, channel, string });
    }

    fn release_all(&mut self) {
        for a in &mut self.active {
            a.len = a.len.min(self.clock.saturating_sub(a.start));
        }
    }

    /// The guitar, if notes are played on it now.
    fn playing_guitar(&self) -> Option<Arc<Guitar>> {
        match (self.instrument, &self.guitar) {
            (Instrument::Guitar, GuitarState::Ready(g)) => Some(g.clone()),
            _ => None,
        }
    }

    fn start_note(&mut self, start: u64, e: NoteEvent) {
        if self.active.len() >= 24 {
            self.active.remove(0);
        }
        let mut inc = TAU * midi_to_hz(e.midi) / SAMPLE_RATE as f64;
        let (mut recording, mut string, mut gain) = (None, 0, 1.0);
        if let Some(g) = self.playing_guitar() {
            let sounding = |a: &&Active| a.recording.is_some() && start < a.start + a.len;
            let busy = self.active.iter().filter(sounding).fold(0, |m, a| m | 1 << a.string);
            let i = g.choose(e.midi, e.string, busy);
            string = g.notes[i].string;
            // a string plays one note at a time
            for a in self.active.iter_mut().filter(|a| a.recording.is_some() && a.string == string) {
                a.len = a.len.min(start.saturating_sub(a.start));
            }
            inc = g.step(i, e.midi, SAMPLE_RATE);
            gain = g.notes[i].gain * GUITAR_GAIN;
            recording = Some(i);
        }
        self.active.push(Active {
            start,
            len: e.len,
            phase: 0.0,
            inc,
            velocity: e.velocity * gain,
            pan: e.pan,
            channel: e.channel.min(CHANNELS - 1),
            recording,
            string,
        });
    }

    /// Fill interleaved stereo f32 samples.
    pub fn render(&mut self, out: &mut [f32]) {
        let guitar = match &self.guitar {
            GuitarState::Ready(g) => Some(g.clone()),
            _ => None,
        };
        for frame in out.chunks_exact_mut(2) {
            if let Some(origin) = self.seq_origin {
                while let Some(e) = self.seq.get(self.seq_next) {
                    if origin + e.start > self.clock {
                        break;
                    }
                    let e = *e;
                    self.start_note(self.clock, e);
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

            // about 5 ms to reach a new volume
            const GLIDE: f32 = 0.004;
            self.now_master += (self.master - self.now_master) * GLIDE;
            for (now, &to) in self.now_volumes.iter_mut().zip(&self.volumes) {
                *now += (to - *now) * GLIDE;
            }
            let (mut l, mut r, mut dry) = (0.0f32, 0.0f32, 0.0f32);
            for a in &mut self.active {
                let t = self.clock.saturating_sub(a.start);
                let p = a.phase;
                let s = match (a.recording, &guitar) {
                    (Some(i), Some(g)) => g.sample(i, p).unwrap_or_else(|| {
                        a.len = 0; // the recording has ended
                        0.0
                    }),
                    (Some(_), None) => 0.0,
                    // soft organ-like tone
                    _ => (p.sin() + 0.35 * (2.0 * p).sin() + 0.12 * (3.0 * p).sin()) as f32,
                };
                let v = s * a.env(t) * a.velocity * self.now_volumes[a.channel];
                l += v * (1.0 - a.pan) * 0.5;
                r += v * (1.0 + a.pan) * 0.5;
                a.phase = p + a.inc;
                if a.recording.is_some() {
                    dry += v;
                } else {
                    a.phase %= TAU;
                }
            }
            if guitar.is_some() {
                let (el, er) = self.room.process(dry * 0.5);
                l += el * ROOM;
                r += er * ROOM;
            }
            let mut click = 0.0;
            for i in 0..self.active_clicks.len() {
                let c = self.active_clicks[i];
                click += self.click_sample(c, self.clock - c.start);
            }
            l += click;
            r += click;
            let gain = self.gain * self.now_master;
            frame[0] = soft_clip(l * gain);
            frame[1] = soft_clip(r * gain);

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

    /// Loudest sample of a held note, half a second long, after changing the synth.
    fn peak(set: impl Fn(&mut Synth), channels: &[usize]) -> f32 {
        let mut s = Synth::new();
        set(&mut s);
        let note = |channel| NoteEvent { start: 4800, len: 48_000, midi: 60, velocity: 0.8, pan: 0.0, channel, string: None };
        s.play(channels.iter().map(|&c| note(c)).collect());
        let mut buf = vec![0.0f32; 48_000];
        s.render(&mut buf);
        buf.iter().fold(0.0, |m, x| m.max(x.abs()))
    }

    #[test]
    fn volumes_apply_per_channel_and_never_clip() {
        let normal = peak(|_| (), &[2]);
        let near = |a: f32, b: f32| (a - b).abs() < 0.02 * b;
        assert!(near(peak(|s| s.volumes[2] = 0.5, &[2]), normal * 0.5));
        assert!(near(peak(|s| s.volumes[1] = 0.0, &[2]), normal), "other channels are left alone");
        assert!(near(peak(|s| s.master = 2.0, &[2]), normal * 2.0));
        assert!(peak(|s| s.volumes[2] = 0.0, &[2]) < 0.001, "0 is silent");
        let loud = peak(|s| (s.master, s.volumes) = (2.0, [2.0; CHANNELS]), &[0, 1, 2, 3]);
        assert!(loud > 0.9 && loud <= 1.0, "{loud}");
    }

    #[test]
    fn volume_changes_while_playing() {
        let mut s = Synth::new();
        s.play(vec![NoteEvent { start: 0, len: 96_000, midi: 60, velocity: 0.8, pan: 0.0, channel: 3, string: None }]);
        let mut buf = vec![0.0f32; 24_000];
        s.render(&mut buf);
        s.volumes[3] = 0.0;
        s.render(&mut buf);
        assert!(s.is_playing());
        assert!(buf[12_000..].iter().all(|x| x.abs() < 0.001));
    }

    /// Rising zero crossings per second of the left side.
    fn heard_hz(buf: &[f32]) -> f32 {
        let l: Vec<f32> = buf.chunks(2).map(|f| f[0]).collect();
        l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * SAMPLE_RATE as f32 / l.len() as f32
    }

    #[test]
    fn guitar_plays_in_tune_and_stops() {
        let g = Guitar::parse(&guitar::test_pack(&[(5, 69), (4, 60)])).unwrap();
        let mut s = Synth::new();
        s.instrument = Instrument::Guitar;
        let note = |midi, string| NoteEvent { start: 0, len: 24_000, midi, velocity: 0.8, pan: 0.0, channel: 0, string };
        let mut buf = vec![0.0f32; 2 * 19_200];
        // not loaded yet: the tone plays
        s.guitar = GuitarState::Loading;
        s.play(vec![note(69, None)]);
        s.render(&mut buf);
        assert!((heard_hz(&buf) - 440.0).abs() < 6.0);
        // loaded; 71 is made from the recording of 69
        s.guitar = GuitarState::Ready(Arc::new(g));
        for (midi, hz) in [(69, 440.0), (71, 493.9)] {
            s.play(vec![note(midi, None)]);
            s.render(&mut buf);
            assert!((heard_hz(&buf) - hz).abs() < 6.0, "{midi}: {}", heard_hz(&buf));
        }
        s.render(&mut buf);
        s.render(&mut vec![0.0; 96_000]);
        assert!(!s.is_playing());
        s.render(&mut buf);
        assert!(buf.iter().all(|v| v.abs() < 1e-3), "silent at the end");
        // two notes on one string: the first is stopped
        s.play(vec![note(69, Some(5)), NoteEvent { start: 4800, ..note(70, Some(5)) }]);
        s.render(&mut vec![0.0; 2 * 4801]);
        assert_eq!(s.active.iter().map(|a| a.len == 24_000).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn sequence_plays_and_ends() {
        let mut s = Synth::new();
        s.play(vec![NoteEvent { start: 100, len: 1000, midi: 60, velocity: 1.0, pan: 0.0, channel: 0, string: None }]);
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
