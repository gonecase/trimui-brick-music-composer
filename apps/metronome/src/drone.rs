//! The drone: a tanpura that plays on, with or without the click.

use crate::page::{add, on_off, step, Line, Page};
use serde::{Deserialize, Serialize};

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
            Line::change("Sa", self.pitch(), "The note you call Sa"),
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

/// Makes the sound.
pub struct Drone {
    pub set: DroneSet,
    /// Sounding now.
    pub live: bool,
    phase: f64,
    now: f32,
}

impl Default for Drone {
    fn default() -> Self {
        Self::new()
    }
}

impl Drone {
    pub fn new() -> Self {
        Self { set: DroneSet::default(), live: false, phase: 0.0, now: 0.0 }
    }

    /// The next sample, left and right.
    pub fn next(&mut self) -> (f32, f32) {
        let to = if self.live { self.set.volume as f32 / 100.0 } else { 0.0 };
        self.now += (to - self.now) * 0.0005;
        if !self.live && self.now < 1e-4 {
            return (0.0, 0.0);
        }
        // a stand-in until the strings are here
        let hz = 440.0 * 2f64.powf((self.set.sa as f64 - 69.0 + self.set.cents as f64 / 100.0) / 12.0);
        self.phase = (self.phase + hz / brick_audio::SAMPLE_RATE as f64).fract();
        let p = self.phase * std::f64::consts::TAU;
        let s = ((p.sin() + 0.5 * (2.0 * p).sin() + 0.3 * (3.0 * p).sin()) * 0.1) as f32 * self.now;
        (s, s)
    }
}
