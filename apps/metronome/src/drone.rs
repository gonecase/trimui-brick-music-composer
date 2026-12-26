//! The drone: a tanpura that plays on, with or without the click.

mod string;
pub mod strings;

use crate::page::{add, on_off, step, Line, Page};
use brick_audio::SAMPLE_RATE;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use strings::{Recording, Strings, Tuning, Workshop};

/// What the first string of the four plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum First {
    #[default]
    Pa,
    Ma,
    Ni,
}

/// Settings, kept with the sounds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DroneSet {
    /// Play it with the click.
    pub on: bool,
    /// Sa as a MIDI number; 48 is C.
    pub sa: u8,
    pub cents: i32,
    pub first: First,
    /// Seconds for one round of the four strings.
    pub round: f32,
    /// Percent.
    pub volume: u32,
}

impl Default for DroneSet {
    fn default() -> Self {
        Self { on: false, sa: 48, cents: 0, first: First::Pa, round: 4.0, volume: 70 }
    }
}

impl DroneSet {
    pub fn pitch(&self) -> &'static str {
        ["C", "C\u{266F}", "D", "E\u{266D}", "E", "F", "F\u{266F}", "G", "A\u{266D}", "A", "B\u{266D}", "B"][self.sa as usize % 12]
    }
}

impl Page for DroneSet {
    fn lines(&self) -> Vec<Line> {
        let first = match self.first {
            First::Pa => "Pa",
            First::Ma => "Ma",
            First::Ni => "Ni",
        };
        vec![
            Line::change("Drone", on_off(self.on), "FN2 does the same on the main screen"),
            Line::change("Sa", format!("{}{}", self.pitch(), self.sa / 12 - 1), "The note you call Sa; C4 is middle C"),
            Line::change("Fine tuning", format!("{:+} cents", self.cents), "To match another instrument"),
            Line::change("First string", first, "Pa for most ragas, Ma or Ni when there is no Pa"),
            Line::change("Speed", format!("{} seconds", self.round), "Time for the four strings"),
            Line::change("Volume", format!("{}%", self.volume), "Of the drone; the clicks have their own"),
        ]
    }

    fn change(&mut self, row: usize, d: i32) {
        match row {
            0 => self.on = !self.on,
            1 => self.sa = add(self.sa as u32, d, 41..=60) as u8,
            2 => self.cents = (self.cents + d * 5).clamp(-50, 50),
            3 => self.first = step(&[First::Pa, First::Ma, First::Ni], self.first, d),
            4 => self.round = (self.round + d as f32 * 0.5).clamp(2.0, 8.0),
            5 => self.volume = add(self.volume, d * 10, 10..=150),
            _ => {}
        }
    }
}

/// Frames between two looks at the settings.
const BLOCK: usize = 128;
/// When each string is plucked, as a part of the round; the last one rings a little longer.
const RHYTHM: [f64; 4] = [0.0, 0.24, 0.48, 0.72];
/// Place of each string between left (-1) and right.
const PLACE: [f32; 4] = [-0.3, 0.15, -0.1, 0.3];
/// Seconds: a finger stops the string before it plucks it again; one tuning goes over into another.
const DAMP: f32 = 0.04;
const BLEND: f32 = 0.12;
/// More than this many sounds at once only happen when the tuning changes all the time.
const VOICES: usize = 24;

/// One pluck that rings.
struct Voice {
    strings: Arc<Strings>,
    string: usize,
    take: usize,
    pos: usize,
    gain: f32,
    /// Fades: how loud now, and the change for each sample until 0 or 1.
    level: f32,
    fade: f32,
}

impl Voice {
    fn out(&mut self, secs: f32) {
        self.fade = -1.0 / (secs * SAMPLE_RATE as f32);
    }

    fn mix(&mut self, out: &mut [[f32; 2]]) {
        let data = self.strings.take(self.string, self.take).get(self.pos..).unwrap_or(&[]);
        let (l, r) = (self.gain * (1.0 - PLACE[self.string]), self.gain * (1.0 + PLACE[self.string]));
        for (o, x) in out.iter_mut().zip(data) {
            self.level = (self.level + self.fade).clamp(0.0, 1.0);
            o[0] += x * l * self.level;
            o[1] += x * r * self.level;
        }
        self.pos += out.len();
    }

    fn done(&self) -> bool {
        self.pos >= self.strings.take(self.string, self.take).len() || (self.level <= 0.0 && self.fade < 0.0)
    }
}

/// Makes the sound. The strings themselves are worked out by another thread; this only mixes them.
pub struct Drone {
    pub set: DroneSet,
    /// Sounding now.
    pub live: bool,
    /// Get the strings ready before the drone is switched on.
    pub early: bool,
    workshop: Workshop,
    strings: Option<Arc<Strings>>,
    voices: Vec<Voice>,
    /// String to pluck next, and the part of a round until then.
    next: usize,
    wait: f64,
    volume: f32,
    seed: u32,
}

impl Default for Drone {
    fn default() -> Self {
        Self::new()
    }
}

impl Drone {
    pub fn new() -> Self {
        Self {
            set: DroneSet::default(),
            live: false,
            early: false,
            workshop: Workshop::open(),
            strings: None,
            voices: Vec::with_capacity(VOICES),
            next: 0,
            wait: 0.0,
            volume: 0.0,
            seed: 0x2545_f491,
        }
    }

    /// Recorded plucks to use instead of the computed string.
    pub fn use_recordings(&mut self, r: Vec<Recording>) {
        self.workshop.use_recordings(r);
    }

    /// Wait until the strings for these settings are there. For tests; the app just goes on.
    pub fn wait_ready(&mut self) {
        while self.strings.as_ref().is_none_or(|s| s.tuning != Tuning::from(&self.set) || !s.complete) {
            self.look();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// Ask for other strings if the settings changed, and take them when they are done.
    fn look(&mut self) {
        self.workshop.ask(Tuning::from(&self.set));
        if self.voices.len() * 2 > VOICES {
            return;
        }
        let Some(new) = self.workshop.take() else { return };
        if self.strings.as_ref().is_some_and(|s| s.tuning != new.tuning || s.recorded != new.recorded) {
            // what rings goes on ringing at the new pitch
            for i in 0..self.voices.len() {
                let v = &mut self.voices[i];
                if v.fade > 0.0 {
                    v.out(BLEND);
                    let fade = -v.fade;
                    let v = Voice { strings: new.clone(), level: 0.0, fade, ..*v };
                    self.voices.push(v);
                }
            }
        }
        self.strings = Some(new);
    }

    /// Evenly spread from -1 to 1.
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn pluck(&mut self) {
        let Some(strings) = self.strings.clone() else { return };
        let string = self.next;
        self.voices.iter_mut().filter(|v| v.string == string && v.fade > 0.0).for_each(|v| v.out(DAMP));
        let take = (self.random() > 0.0) as usize;
        let gain = 1.0 + 0.12 * self.random();
        self.voices.push(Voice { strings, string, take, pos: 0, gain, level: 1.0, fade: 1.0 });
        self.next = (string + 1) % 4;
        let gap = (RHYTHM[self.next] - RHYTHM[string]).rem_euclid(1.0);
        self.wait += gap * (1.0 + 0.03 * self.random() as f64);
    }

    /// Fill `out` (left, right, ...) with the drone.
    pub fn render(&mut self, out: &mut [f32]) {
        let (frames, _) = out.as_chunks_mut::<2>();
        for block in frames.chunks_mut(BLOCK) {
            block.fill([0.0; 2]);
            if self.live || self.early {
                self.look();
            }
            if !self.live && self.volume < 1e-4 {
                self.voices.clear();
                (self.next, self.wait, self.volume) = (0, 0.0, 0.0);
                continue;
            }
            if self.strings.is_none() {
                continue;
            }
            if self.wait <= 0.0 && self.voices.len() < VOICES {
                self.pluck();
            }
            self.wait -= block.len() as f64 / (self.set.round.max(0.5) as f64 * SAMPLE_RATE as f64);
            self.voices.iter_mut().for_each(|v| v.mix(block));
            self.voices.retain(|v| !v.done());
            let to = if self.live { self.set.volume as f32 / 100.0 } else { 0.0 };
            for f in block {
                self.volume += (to - self.volume) * 0.0003;
                *f = f.map(|s| s * self.volume);
            }
        }
    }
}
