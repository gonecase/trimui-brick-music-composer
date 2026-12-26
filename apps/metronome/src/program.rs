//! What the engine plays: stretches of time, and hits in them. Time is in beats, so the tempo can
//! change at any moment.

use crate::sounds::Sound;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Accent,
    #[default]
    Normal,
    Soft,
}

impl Level {
    pub fn gain(self) -> f32 {
        match self {
            Level::Accent => 1.0,
            Level::Normal => 0.7,
            Level::Soft => 0.35,
        }
    }
}

/// One sound, `at` beats after the start of its cycle or segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub at: f64,
    pub sound: Sound,
    /// Changes the pitch and the loudness.
    pub level: Level,
    /// Volume on top of the level, 1.0 = normal.
    pub gain: f32,
    /// What is said, if the sound speaks (see `words`); 0 = nothing.
    pub word: u8,
    /// Spoken words of one layer cut each other off.
    pub layer: u8,
    /// Beat of the bar, from 0, for a click whose segment does not begin with a bar.
    pub beat: Option<u32>,
    /// Part of a written rhythm or a cue: "Clicks left" does not touch it.
    pub written: bool,
}

impl Hit {
    pub fn new(at: f64, sound: Sound, level: Level) -> Self {
        Self { at, sound, level, gain: 1.0, word: 0, layer: 0, beat: None, written: false }
    }
}

/// Something that repeats: a bar, a tala, a cycle with layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Cycle {
    pub beats: f64,
    /// In order of time, all before `beats`.
    pub hits: Vec<Hit>,
}

impl Cycle {
    pub fn new(beats: f64, mut hits: Vec<Hit>) -> Self {
        hits.retain(|h| h.at >= 0.0 && h.at < beats - 1e-9);
        hits.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self { beats, hits }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub beats: f64,
    /// Times the tempo: 0.5 is half as fast.
    pub speed: f64,
    pub hits: Arc<[Hit]>,
}

/// Segments one after the other; after the last one it goes on at segment `again`, or stops if
/// there is no such segment. Segments before `again` play once, such as a count-in.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub segments: Vec<Segment>,
    pub again: usize,
    /// Beats in a bar, if a round can have several bars.
    pub bar: Option<u32>,
}

impl Program {
    /// One cycle, over and over.
    pub fn repeat(c: &Cycle) -> Self {
        Self { segments: vec![c.segment(1.0)], again: 0, bar: None }
    }

    /// Number of segments that play once, before those that repeat.
    pub fn once(&self) -> usize {
        if self.again < self.segments.len() { self.again } else { 0 }
    }

    /// The same places in time, so one can take over from the other in the middle.
    pub fn same_shape(&self, o: &Program) -> bool {
        let same = |(a, b): (&Segment, &Segment)| a.beats == b.beats;
        self.again == o.again && self.segments.len() == o.segments.len() && self.segments.iter().zip(&o.segments).all(same)
    }
}

impl Cycle {
    pub fn segment(&self, speed: f64) -> Segment {
        Segment { beats: self.beats, speed, hits: self.hits.clone().into() }
    }
}
