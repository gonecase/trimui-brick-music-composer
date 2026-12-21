//! Metronome: settings (saved in prefs.json) and the clicks for a stretch of the score.

use crate::model::{BarSettings, Dur, Score};
use brick_audio::{ClickLevel, ClickSound};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Metronome {
    /// Click along when playing (Start).
    pub on: bool,
    /// Bars of clicks before playback starts (0-2).
    pub count_in: u32,
    /// Louder, higher click on the first beat of each bar.
    pub accent: bool,
    /// Count 6/8, 9/8 and 12/8 in dotted beats (2, 3, 4) instead of every eighth.
    pub compound: bool,
    /// Clicks per beat: 1 = beats only, 2-4 = subdivisions.
    pub subdivide: u32,
    pub sound: SoundName,
    /// Percent, 10-100.
    pub volume: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SoundName {
    #[default]
    Click,
    Wood,
    Beep,
}

impl SoundName {
    pub const ALL: [SoundName; 3] = [SoundName::Click, SoundName::Wood, SoundName::Beep];

    pub fn name(self) -> &'static str {
        match self {
            SoundName::Click => "click",
            SoundName::Wood => "woodblock",
            SoundName::Beep => "beep",
        }
    }

    pub fn sound(self) -> ClickSound {
        match self {
            SoundName::Click => ClickSound::Click,
            SoundName::Wood => ClickSound::Wood,
            SoundName::Beep => ClickSound::Beep,
        }
    }
}

impl Default for Metronome {
    fn default() -> Self {
        Self { on: false, count_in: 0, accent: true, compound: true, subdivide: 1, sound: SoundName::Click, volume: 70 }
    }
}

impl Metronome {
    /// Beat length in ticks and beats per bar for a time signature.
    pub fn pulse(&self, s: &BarSettings) -> (u32, u32) {
        let unit = Dur::from_beat_unit(s.beat_unit).ticks();
        if self.compound && s.beat_unit >= 8 && s.beats_per_bar > 3 && s.beats_per_bar.is_multiple_of(3) {
            (unit * 3, s.beats_per_bar / 3)
        } else {
            (unit, s.beats_per_bar)
        }
    }

    /// Clicks of one bar as (tick from the bar's start, level).
    fn bar_clicks(&self, s: &BarSettings) -> Vec<(f64, ClickLevel)> {
        let (beat, beats) = self.pulse(s);
        let sub = self.subdivide.max(1);
        let mut out = Vec::new();
        for b in 0..beats {
            for k in 0..sub {
                let level = match (b, k) {
                    (0, 0) if self.accent => ClickLevel::Accent,
                    (_, 0) => ClickLevel::Beat,
                    _ => ClickLevel::Sub,
                };
                out.push(((b * beat) as f64 + k as f64 * beat as f64 / sub as f64, level));
            }
        }
        out
    }

    /// Clicks from tick `from` (a bar start) up to `to`, as (tick, level).
    pub fn clicks(&self, score: &Score, from: u32, to: u32) -> Vec<(f64, ClickLevel)> {
        let mut out = Vec::new();
        let mut bar = score.bar_at(from);
        while bar.start < to {
            for (t, level) in self.bar_clicks(&bar.settings) {
                let tick = bar.start as f64 + t;
                if tick >= from as f64 && tick < to as f64 {
                    out.push((tick, level));
                }
            }
            bar = score.bar(bar.index + 1);
        }
        out
    }

    /// Count-in before `from`: its length in ticks and its clicks (ticks from the count-in's start).
    pub fn count_in_clicks(&self, score: &Score, from: u32) -> (u32, Vec<(f64, ClickLevel)>) {
        let s = score.bar_at(from).settings;
        let bar = s.bar_ticks();
        let mut out = Vec::new();
        for i in 0..self.count_in {
            out.extend(self.bar_clicks(&s).into_iter().map(|(t, l)| ((i * bar) as f64 + t, l)));
        }
        (bar * self.count_in, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bs(beats: u32, unit: u32) -> BarSettings {
        BarSettings { beats_per_bar: beats, beat_unit: unit, key_fifths: 0 }
    }

    #[test]
    fn pulses() {
        let m = Metronome::default();
        assert_eq!(m.pulse(&bs(4, 4)), (4, 4));
        assert_eq!(m.pulse(&bs(6, 8)), (6, 2));
        assert_eq!(m.pulse(&bs(12, 8)), (6, 4));
        assert_eq!(m.pulse(&bs(3, 8)), (2, 3));
        assert_eq!(Metronome { compound: false, ..m }.pulse(&bs(6, 8)), (2, 6));
    }

    #[test]
    fn clicks_follow_meter_changes_and_subdivide() {
        let mut score = Score::empty();
        score.set_settings(1, bs(3, 4));
        let m = Metronome { subdivide: 2, count_in: 1, ..Default::default() };
        let c = m.clicks(&score, 0, 28);
        assert_eq!(c.len(), 8 + 6);
        assert_eq!(c[0], (0.0, ClickLevel::Accent));
        assert_eq!(c[1], (2.0, ClickLevel::Sub));
        assert_eq!(c[2], (4.0, ClickLevel::Beat));
        assert_eq!(c[8], (16.0, ClickLevel::Accent));
        let (len, ci) = m.count_in_clicks(&score, 16);
        assert_eq!((len, ci.len()), (12, 6));
        let triplets = Metronome { subdivide: 3, ..Default::default() }.clicks(&score, 0, 4);
        assert!((triplets[1].0 - 4.0 / 3.0).abs() < 1e-9);
    }
}
